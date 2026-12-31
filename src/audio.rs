//! Captura del audio que suena en la compu (loopback de WASAPI), en mono a 16 kHz.

use std::collections::VecDeque;
use std::error::Error;
use std::thread::sleep;
use std::time::{Duration, Instant};

use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

pub type Res<T> = Result<T, Box<dyn Error>>;

/// Lo que espera tinyasr: mono, f32 en [-1, 1], 16 kHz.
pub const HZ: u32 = 16_000;

const BUFFER_HNS: i64 = 2_000_000; // 200 ms en unidades de 100 ns
const ESPERA: Duration = Duration::from_millis(10);
const REVISAR_SALIDA: Duration = Duration::from_secs(1);
/// Retraso a partir del cual se considera que no está sonando nada.
const HUECO: u64 = HZ as u64 / 5;
/// Margen que se deja sin rellenar, por si hay audio en camino.
const MARGEN: u64 = HZ as u64 / 10;

/// Windows no entrega muestras cuando nada suena. Devuelve cuántas muestras de silencio
/// faltan para que el audio siga el paso del reloj.
fn silencio_faltante(transcurrido: Duration, entregadas: u64) -> usize {
    let esperadas = transcurrido.as_millis() as u64 * HZ as u64 / 1000;
    if esperadas > entregadas + HUECO {
        (esperadas - entregadas - MARGEN) as usize
    } else {
        0
    }
}

fn sacar_muestras(bytes: &mut VecDeque<u8>) -> Vec<f32> {
    let completos = bytes.len() / 4 * 4;
    let crudo: Vec<u8> = bytes.drain(..completos).collect();
    crudo
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

/// Entrega el audio a `recibir` hasta que devuelva `false`. Si cambia la salida
/// predeterminada (por ejemplo, al conectar audífonos), sigue con la nueva.
pub fn capturar(mut recibir: impl FnMut(&[f32]) -> Res<bool>) -> Res<()> {
    let _com = windows_core::init_mta()?;
    let dispositivos = DeviceEnumerator::new()?;
    let inicio = Instant::now();
    let mut entregadas = 0u64;

    loop {
        let salida = dispositivos.get_default_device(Direction::Render)?;
        let id = salida.get_id()?;
        eprintln!("Escuchando: {}", salida.get_friendlyname()?);

        let mut cliente = salida.get_iaudioclient()?;
        let formato = WaveFormat::new(32, 32, SampleType::Float, HZ as usize, 1, None);
        let modo = StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns: BUFFER_HNS,
        };
        // Capturar desde un dispositivo de salida es lo que activa el loopback.
        cliente.initialize_client(&formato, Direction::Capture, modo, None)?;
        let captura = cliente.get_audiocaptureclient()?;
        cliente.start_stream()?;

        let mut bytes = VecDeque::new();
        let mut revision = Instant::now();
        loop {
            while captura.get_next_packet_size()?.unwrap_or(0) > 0 {
                captura.read_from_device_to_deque(&mut bytes)?;
            }
            let mut bloque = sacar_muestras(&mut bytes);
            if bloque.is_empty() {
                bloque.resize(silencio_faltante(inicio.elapsed(), entregadas), 0.0);
            }
            if !bloque.is_empty() {
                entregadas += bloque.len() as u64;
                if !recibir(&bloque)? {
                    cliente.stop_stream()?;
                    return Ok(());
                }
            }
            if revision.elapsed() >= REVISAR_SALIDA {
                revision = Instant::now();
                if dispositivos.get_default_device(Direction::Render)?.get_id()? != id {
                    cliente.stop_stream()?;
                    break;
                }
            }
            sleep(ESPERA);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_rellena_si_va_al_dia() {
        assert_eq!(silencio_faltante(Duration::from_secs(1), 16_000), 0);
        assert_eq!(silencio_faltante(Duration::from_secs(1), 12_800), 0);
        assert_eq!(silencio_faltante(Duration::from_secs(1), 20_000), 0);
    }

    #[test]
    fn rellena_el_hueco_menos_el_margen() {
        assert_eq!(silencio_faltante(Duration::from_secs(2), 16_000), 14_400);
    }

    #[test]
    fn conserva_los_bytes_incompletos() {
        let mut b: VecDeque<u8> = 0.5f32.to_le_bytes().into_iter().chain([1, 2]).collect();
        assert_eq!(sacar_muestras(&mut b), vec![0.5]);
        assert_eq!(b.len(), 2);
    }
}
