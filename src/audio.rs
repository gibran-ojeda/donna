//! Captura con WASAPI, en mono a 16 kHz: lo que suena en la compu (loopback) y el
//! micrófono, este último mientras una app de reuniones lo tiene abierto o si se pide dejarlo abierto.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::thread::sleep;
use std::time::{Duration, Instant};

use wasapi::{
    AudioClientProperties, Device, DeviceEnumerator, Direction, SampleType, SessionState, StreamCategory, StreamMode,
    WaveFormat,
};

use crate::ritmo::{Entrega, sacar_muestras};
use crate::{HZ, Res, windows};

const BUFFER_HNS: i64 = 20_000_000; // 2 s en unidades de 100 ns: aguanta si la compu se atora
const ESPERA: Duration = Duration::from_millis(10);
/// Cada cuánto se revisa si cambió el dispositivo o si alguien abrió o cerró el micrófono.
const REVISION: Duration = Duration::from_millis(500);

/// Apps de reuniones que activan el micrófono. Meet corre dentro de Chrome.
pub const APPS_DE_REUNION: &[&str] = &["ms-teams.exe", "teams.exe", "chrome.exe"];

#[derive(Clone, Debug)]
pub enum Fuente {
    Compu,
    /// El que tenga abierto una de estas apps. Si ninguna lo usa, el de siempre, solo cuando `abierto` lo permite.
    Microfono {
        apps: Vec<String>,
        abierto: Arc<AtomicBool>,
    },
}

/// Lo que está haciendo una captura.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Estado {
    Escuchando {
        dispositivo: String,
        app: Option<String>,
    },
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

/// Apps, distintas de Donna, con el micrófono abierto. Requiere COM iniciado.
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
                    app: windows::nombre_proceso(pid).unwrap_or_else(|| format!("proceso {pid}")),
                    dispositivo: entradas.get_device_at_index(i)?,
                });
            }
        }
    }
    Ok(usos)
}

/// El dispositivo que toca capturar ahora y, si es micrófono, la app que lo abrió; `None` si no hay que captar nada.
fn elegir(fuente: &Fuente, dispositivos: &DeviceEnumerator) -> Res<Option<(Device, Option<String>)>> {
    match fuente {
        Fuente::Compu => Ok(Some((dispositivos.get_default_device(Direction::Render)?, None))),
        Fuente::Microfono { apps, abierto } => match apps_con_microfono(dispositivos)?
            .into_iter()
            .find(|uso| apps.iter().any(|a| a.eq_ignore_ascii_case(&uso.app)))
        {
            Some(uso) => Ok(Some((uso.dispositivo, Some(uso.app)))),
            None if abierto.load(Relaxed) => Ok(Some((dispositivos.get_default_device(Direction::Capture)?, None))),
            None => Ok(None),
        },
    }
}

/// Entrega el audio a `recibir` hasta que devuelva `false`. El audio va siempre al paso
/// del reloj desde `inicio`: si no hay nada que captar, llega silencio.
pub fn capturar(
    fuente: &Fuente,
    inicio: Instant,
    avisar: impl Fn(Estado),
    mut recibir: impl FnMut(Vec<f32>) -> bool,
) -> Res<()> {
    windows_core::init_mta()?;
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
    let modo = StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: BUFFER_HNS };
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
