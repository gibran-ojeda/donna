//! Mantiene el audio al paso del reloj, rellenando con silencio lo que Windows no entrega.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use crate::HZ;

/// Retraso a partir del cual se considera que no está llegando audio.
const HUECO: u64 = 3_200; // 0.2 s
/// Mientras sigue llegando audio se tolera más retraso: rellenar ahí cortaría las palabras.
const HUECO_CON_AUDIO: u64 = 16_000; // 1 s
/// Tiempo sin recibir audio para considerar que se detuvo.
const PAUSA: Duration = Duration::from_millis(500);
/// Margen que se deja sin rellenar, por si hay audio en camino.
const MARGEN: u64 = 1_600; // 0.1 s

/// Entrega el audio al paso del reloj.
pub(crate) struct Entrega<'a> {
    pub(crate) inicio: Instant,
    pub(crate) entregadas: u64,
    pub(crate) ultimo_audio: Option<Instant>,
    pub(crate) recibir: &'a mut dyn FnMut(Vec<f32>) -> bool,
}

impl Entrega<'_> {
    /// Un bloque vacío significa que no llegó audio: se rellena con silencio si hace falta.
    pub(crate) fn enviar(&mut self, mut bloque: Vec<f32>) -> bool {
        // El hueco va antes del audio que llega, para no recorrer los tiempos.
        let fluye = self.ultimo_audio.is_some_and(|t| t.elapsed() < PAUSA);
        let tolerancia = if fluye { HUECO_CON_AUDIO } else { HUECO };
        let falta = silencio_faltante(self.inicio.elapsed(), self.entregadas + bloque.len() as u64, tolerancia);
        if !bloque.is_empty() {
            self.ultimo_audio = Some(Instant::now());
        }
        if falta > 0 {
            bloque.splice(0..0, std::iter::repeat_n(0.0, falta));
        }
        self.entregadas += bloque.len() as u64;
        // También se llama con bloques vacíos: así quien recibe puede pedir que termine.
        (self.recibir)(bloque)
    }
}

/// Windows no entrega muestras cuando nada suena. Devuelve cuántas muestras de silencio
/// faltan para que el audio siga el paso del reloj.
fn silencio_faltante(transcurrido: Duration, entregadas: u64, tolerancia: u64) -> usize {
    let esperadas =
        transcurrido.as_secs() * u64::from(HZ) + u64::from(transcurrido.subsec_millis()) * u64::from(HZ) / 1000;
    if esperadas > entregadas + tolerancia { usize::try_from(esperadas - entregadas - MARGEN).unwrap_or(0) } else { 0 }
}

pub(crate) fn sacar_muestras(bytes: &mut VecDeque<u8>) -> Vec<f32> {
    let completos = bytes.len() / 4 * 4;
    let crudo: Vec<u8> = bytes.drain(..completos).collect();
    let (muestras, _) = crudo.as_chunks::<4>();
    muestras.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_rellena_si_va_al_dia() {
        assert_eq!(silencio_faltante(Duration::from_secs(1), 16_000, HUECO), 0);
        assert_eq!(silencio_faltante(Duration::from_secs(1), 12_800, HUECO), 0);
        assert_eq!(silencio_faltante(Duration::from_secs(1), 20_000, HUECO), 0);
    }

    #[test]
    fn rellena_el_hueco_menos_el_margen() {
        assert_eq!(silencio_faltante(Duration::from_secs(2), 16_000, HUECO), 14_400);
    }

    #[test]
    fn el_silencio_va_antes_del_audio() {
        let mut recibido = Vec::new();
        let mut recibir = |b: Vec<f32>| {
            recibido = b;
            true
        };
        let inicio = Instant::now().checked_sub(Duration::from_secs(1)).unwrap();
        Entrega { inicio, entregadas: 0, ultimo_audio: None, recibir: &mut recibir }.enviar(vec![0.5; 10]);
        assert!(recibido.len() > 14_000 && recibido[0] == 0.0);
        assert_eq!(recibido[recibido.len() - 10..], [0.5; 10]);
    }

    #[test]
    fn no_corta_el_audio_que_va_llegando() {
        let mut total = 0;
        let mut recibir = |b: Vec<f32>| {
            total += b.len();
            true
        };
        let inicio = Instant::now().checked_sub(Duration::from_millis(500)).unwrap();
        let ultimo_audio = Some(Instant::now());
        let mut e = Entrega { inicio, entregadas: 0, ultimo_audio, recibir: &mut recibir };
        e.enviar(vec![0.5; 160]);
        e.enviar(Vec::new());
        assert_eq!(total, 160);
    }

    #[test]
    fn conserva_los_bytes_incompletos() {
        let mut b: VecDeque<u8> = 0.5f32.to_le_bytes().into_iter().chain([1, 2]).collect();
        assert_eq!(sacar_muestras(&mut b), vec![0.5]);
        assert_eq!(b.len(), 2);
    }
}
