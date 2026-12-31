//! Captura con WASAPI, en mono a 16 kHz: lo que suena en la compu (loopback) y el
//! micrófono, este último solo mientras otra app lo tiene abierto.

use std::collections::VecDeque;
use std::error::Error;
use std::thread::sleep;
use std::time::{Duration, Instant};

use wasapi::{
    AudioClientProperties, Device, DeviceEnumerator, Direction, SampleType, SessionState, StreamCategory, StreamMode,
    WaveFormat,
};

pub type Res<T> = Result<T, Box<dyn Error>>;

/// Lo que espera tinyasr: mono, f32 en [-1, 1], 16 kHz.
pub const HZ: u32 = 16_000;

const BUFFER_HNS: i64 = 20_000_000; // 2 s en unidades de 100 ns: aguanta si la compu se atora
const ESPERA: Duration = Duration::from_millis(10);
/// Cada cuánto se revisa si cambió el dispositivo o si alguien abrió o cerró el micrófono.
const REVISION: Duration = Duration::from_millis(500);
/// Retraso a partir del cual se considera que no está llegando audio.
const HUECO: u64 = HZ as u64 / 5;
/// Mientras sigue llegando audio se tolera más retraso: rellenar ahí cortaría las palabras.
const HUECO_CON_AUDIO: u64 = HZ as u64;
/// Tiempo sin recibir audio para considerar que se detuvo.
const PAUSA: Duration = Duration::from_millis(500);
/// Margen que se deja sin rellenar, por si hay audio en camino.
const MARGEN: u64 = HZ as u64 / 10;

/// Apps de reuniones que activan el micrófono. Meet corre dentro de Chrome.
pub const APPS_DE_REUNION: &[&str] = &["ms-teams.exe", "teams.exe", "chrome.exe"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fuente {
    Compu,
    /// Solo mientras una de estas apps tenga abierto un micrófono.
    Microfono { apps: Vec<String> },
}

/// Lo que está haciendo una captura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    Escuchando { dispositivo: String, app: Option<String> },
    /// Ninguna app de reuniones tiene abierto el micrófono.
    EnEspera,
    /// Sin cancelación de eco: con bocinas, la reunión se cuela por el micrófono.
    SinCancelacionDeEco,
    Error(String),
}

/// Una app que está usando un micrófono ahora mismo.
pub struct UsoMicrofono {
    pub app: String,
    pub dispositivo: Device,
}

/// Apps, distintas de Emily, con el micrófono abierto. Requiere COM iniciado.
pub fn apps_con_microfono(dispositivos: &DeviceEnumerator) -> Res<Vec<UsoMicrofono>> {
    let mut usos = Vec::new();
    let entradas = dispositivos.get_device_collection(Direction::Capture)?;
    for i in 0..entradas.get_nbr_devices()? {
        let dispositivo = entradas.get_device_at_index(i)?;
        let sesiones = dispositivo.get_iaudiosessionmanager()?.get_audiosessionenumerator()?;
        for sesion in &sesiones {
            let sesion = sesion?;
            // Una sesión que se cierra a media consulta da error: cuenta como cerrada.
            let (Ok(SessionState::Active), Ok(pid)) = (sesion.get_state(), sesion.get_process_id()) else {
                continue;
            };
            if pid != 0 && pid != std::process::id() {
                usos.push(UsoMicrofono {
                    app: nombre_proceso(pid),
                    dispositivo: entradas.get_device_at_index(i)?,
                });
            }
        }
    }
    Ok(usos)
}

fn nombre_proceso(pid: u32) -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(acceso: u32, heredar: i32, pid: u32) -> isize;
        fn QueryFullProcessImageNameW(proceso: isize, opciones: u32, texto: *mut u16, largo: *mut u32) -> i32;
        fn CloseHandle(objeto: isize) -> i32;
    }
    const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    let mut texto = [0u16; 1024];
    let mut largo = texto.len() as u32;
    // SAFETY: `largo` es el tamaño real de `texto`, y el proceso se cierra solo si se abrió.
    let ok = unsafe {
        let proceso = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        proceso != 0 && {
            let r = QueryFullProcessImageNameW(proceso, 0, texto.as_mut_ptr(), &mut largo);
            CloseHandle(proceso);
            r != 0
        }
    };
    if !ok {
        return format!("proceso {pid}");
    }
    let ruta = String::from_utf16_lossy(&texto[..largo as usize]);
    ruta.rsplit('\\').next().unwrap_or(&ruta).to_string()
}

/// El dispositivo que toca capturar ahora y, si es micrófono, la app que lo abrió; `None` si no hay que captar nada.
fn elegir(fuente: &Fuente, dispositivos: &DeviceEnumerator) -> Res<Option<(Device, Option<String>)>> {
    match fuente {
        Fuente::Compu => Ok(Some((dispositivos.get_default_device(Direction::Render)?, None))),
        Fuente::Microfono { apps } => match apps_con_microfono(dispositivos)?
            .into_iter()
            .find(|uso| apps.iter().any(|a| a.eq_ignore_ascii_case(&uso.app)))
        {
            Some(uso) => Ok(Some((uso.dispositivo, Some(uso.app)))),
            None => Ok(None),
        },
    }
}

/// Entrega el audio a `recibir` hasta que devuelva `false`. El audio va siempre al paso
/// del reloj desde `inicio`: si no hay nada que captar, llega silencio.
pub fn capturar(fuente: &Fuente, inicio: Instant, avisar: impl Fn(Estado), mut recibir: impl FnMut(Vec<f32>) -> bool) -> Res<()> {
    let _com = windows_core::init_mta()?;
    let dispositivos = DeviceEnumerator::new()?;
    let mut entrega = Entrega { inicio, entregadas: 0, ultimo_audio: None, recibir: &mut recibir };
    let mut ultimo = None;
    let mut avisar = |estado: Estado| {
        if ultimo.as_ref() != Some(&estado) {
            avisar(estado.clone());
            ultimo = Some(estado);
        }
    };

    loop {
        let resultado = match elegir(fuente, &dispositivos) {
            Ok(Some((dispositivo, app))) => {
                avisar(Estado::Escuchando { dispositivo: dispositivo.get_friendlyname().unwrap_or_default(), app });
                capturar_dispositivo(fuente, &dispositivos, &dispositivo, &mut entrega, &mut avisar)
            }
            Ok(None) => {
                avisar(Estado::EnEspera);
                sleep(REVISION);
                Ok(entrega.enviar(Vec::new()))
            }
            Err(e) => Err(e),
        };
        match resultado {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            // Por ejemplo, se desconectó el dispositivo: se vuelve a intentar.
            Err(e) => {
                avisar(Estado::Error(e.to_string()));
                sleep(REVISION);
                if !entrega.enviar(Vec::new()) {
                    return Ok(());
                }
            }
        }
    }
}

/// Captura hasta que cambie el dispositivo que toca (`true`) o haya que terminar (`false`).
fn capturar_dispositivo(
    fuente: &Fuente,
    dispositivos: &DeviceEnumerator,
    dispositivo: &Device,
    entrega: &mut Entrega,
    avisar: &mut dyn FnMut(Estado),
) -> Res<bool> {
    let id = dispositivo.get_id()?;
    let mut cliente = dispositivo.get_iaudioclient()?;
    if matches!(fuente, Fuente::Microfono { .. }) {
        // Pide a Windows el procesamiento de llamadas, que incluye quitar el eco si el equipo lo soporta.
        cliente.set_properties(AudioClientProperties::new().set_category(StreamCategory::Communications))?;
    }
    let formato = WaveFormat::new(32, 32, SampleType::Float, HZ as usize, 1, None);
    let modo = StreamMode::PollingShared {
        autoconvert: true,
        buffer_duration_hns: BUFFER_HNS,
    };
    // Con un dispositivo de salida, pedir captura activa el loopback.
    cliente.initialize_client(&formato, Direction::Capture, modo, None)?;
    if matches!(fuente, Fuente::Microfono { .. }) && !cliente.is_aec_supported().unwrap_or(false) {
        avisar(Estado::SinCancelacionDeEco);
    }
    let captura = cliente.get_audiocaptureclient()?;
    cliente.start_stream()?;

    let mut bytes = VecDeque::new();
    let mut revision = Instant::now();
    loop {
        while captura.get_next_packet_size()?.unwrap_or(0) > 0 {
            captura.read_from_device_to_deque(&mut bytes)?;
        }
        if !entrega.enviar(sacar_muestras(&mut bytes)) {
            return Ok(false);
        }
        if revision.elapsed() >= REVISION {
            revision = Instant::now();
            match elegir(fuente, dispositivos)? {
                Some((actual, _)) if actual.get_id()? == id => {}
                _ => return Ok(true),
            }
        }
        sleep(ESPERA);
    }
}

struct Entrega<'a> {
    inicio: Instant,
    entregadas: u64,
    ultimo_audio: Option<Instant>,
    recibir: &'a mut dyn FnMut(Vec<f32>) -> bool,
}

impl Entrega<'_> {
    /// Un bloque vacío significa que no llegó audio: se rellena con silencio si hace falta.
    fn enviar(&mut self, mut bloque: Vec<f32>) -> bool {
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
    let esperadas = transcurrido.as_millis() as u64 * HZ as u64 / 1000;
    if esperadas > entregadas + tolerancia {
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
        let inicio = Instant::now() - Duration::from_secs(1);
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
        let inicio = Instant::now() - Duration::from_millis(500);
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
