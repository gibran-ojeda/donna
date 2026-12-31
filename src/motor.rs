//! Une captura, modelo y archivo en segundo plano. Lo usan la barrita y la terminal.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread;
use std::time::Instant;

use crate::audio::{self, Estado, Fuente};
use crate::ritmo::Ganancia;
use crate::transcribir::{self, Quien, Transcriptor};
use crate::{HZ, Res, windows};

pub struct Opciones {
    pub salida: PathBuf,
    /// "es", "en" o "auto".
    pub idioma: String,
    pub nombres: Vec<String>,
    /// Apps que activan el micrófono.
    pub apps: Vec<String>,
    /// Carpeta con los modelos de tinyasr.
    pub modelos: PathBuf,
    /// Archivo del modelo de huella de voz.
    pub huella: PathBuf,
    /// Guarda también el audio en `<prefijo>-compu.wav` y `<prefijo>-microfono.wav`.
    pub wav: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pista {
    Compu,
    Microfono,
}

pub enum Aviso {
    /// Los modelos ya cargaron y empezó la captura.
    Escuchando,
    Estado(Pista, Estado),
    /// Una frase final, ya guardada en el archivo.
    Linea(String),
    /// Lo que se va oyendo; reemplaza al parcial anterior de esa pista.
    Parcial(Pista, String),
    /// Terminó; con el error, si lo hubo.
    Fin(Result<(), String>),
}

/// Cuánto se puede subir cada pista. El silencio de la compu es perfecto; el del micrófono
/// trae ruido del cuarto, y subirlo de más lo convertiría en voz falsa.
const GANANCIA_COMPU: f32 = 10_000.0;
const GANANCIA_MICROFONO: f32 = 20.0;

/// Una transcripción en marcha.
pub struct Motor {
    seguir: Arc<AtomicBool>,
    niveles: Arc<[AtomicU32; 2]>,
}

impl Motor {
    pub fn iniciar(opciones: Opciones, avisar: impl Fn(Aviso) + Send + Sync + 'static) -> Motor {
        let motor = Motor { seguir: Arc::new(AtomicBool::new(true)), niveles: Arc::default() };
        let (seguir, niveles) = (motor.seguir.clone(), motor.niveles.clone());
        thread::spawn(move || {
            let avisar = Arc::new(avisar);
            let r = trabajar(opciones, &seguir, &niveles, &avisar);
            seguir.store(false, Relaxed); // si falló, que también paren las capturas
            avisar(Aviso::Fin(r.map_err(|e| e.to_string())));
        });
        motor
    }

    /// Pide terminar; `Aviso::Fin` llega cuando todo quedó guardado.
    pub fn detener(&self) {
        self.seguir.store(false, Relaxed);
    }

    /// Pico de audio (0 a 1) desde la última consulta.
    #[must_use]
    pub fn nivel(&self, pista: Pista) -> f32 {
        f32::from_bits(self.niveles[pista as usize].swap(0, Relaxed))
    }
}

type Wav = hound::WavWriter<std::io::BufWriter<File>>;

fn crear_wav(ruta: String) -> Res<Wav> {
    let formato =
        hound::WavSpec { channels: 1, sample_rate: HZ, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    Ok(Wav::create(ruta, formato)?)
}

fn trabajar(
    o: Opciones,
    seguir: &Arc<AtomicBool>,
    niveles: &Arc<[AtomicU32; 2]>,
    avisar: &Arc<impl Fn(Aviso) + Send + Sync + 'static>,
) -> Res<()> {
    let modelos = transcribir::cargar_modelos(&o.modelos, &o.huella)?;
    if let Some(carpeta) = o.salida.parent() {
        std::fs::create_dir_all(carpeta)?;
    }
    let mut archivo = OpenOptions::new().create_new(true).write(true).open(&o.salida)?;

    let (tx, rx) = mpsc::channel();
    let inicio = Instant::now();
    let mut pistas = Vec::new();
    for (pista, fuente, maxima, quien, nombre) in [
        (Pista::Compu, Fuente::Compu, GANANCIA_COMPU, Quien::Reunion, "compu"),
        (Pista::Microfono, Fuente::Microfono { apps: o.apps }, GANANCIA_MICROFONO, Quien::Yo, "microfono"),
    ] {
        let wav = o.wav.as_ref().map(|p| crear_wav(format!("{p}-{nombre}.wav"))).transpose()?;
        let transcriptor = Transcriptor::nuevo(&modelos, &o.idioma, quien, &o.nombres)?;
        pistas.push((pista, transcriptor, wav, String::new()));

        let (tx, seguir, niveles, avisar) = (tx.clone(), seguir.clone(), niveles.clone(), avisar.clone());
        let mut ganancia = Ganancia::nueva(maxima);
        thread::spawn(move || {
            let r = audio::capturar(
                &fuente,
                inicio,
                |estado| avisar(Aviso::Estado(pista, estado)),
                |mut bloque| {
                    ganancia.aplicar(&mut bloque);
                    let pico = bloque.iter().fold(0f32, |p, m| p.max(m.abs()));
                    // En f32 no negativos, comparar los bits equivale a comparar los valores.
                    niveles[pista as usize].fetch_max(pico.to_bits(), Relaxed);
                    seguir.load(Relaxed) && (bloque.is_empty() || tx.send((pista as usize, bloque)).is_ok())
                },
            );
            if let Err(e) = r {
                avisar(Aviso::Estado(pista, Estado::Error(e.to_string())));
            }
        });
    }
    drop(tx); // al terminar las capturas se cierra el canal
    avisar(Aviso::Escuchando);

    let mut guardar = |lineas: Vec<String>| -> Res<()> {
        for linea in lineas {
            writeln!(archivo, "{linea}")?;
            avisar(Aviso::Linea(linea));
        }
        Ok(archivo.flush()?)
    };
    for (n, bloque) in rx {
        let (pista, transcriptor, wav, parcial) = &mut pistas[n];
        if let Some(wav) = wav {
            for &m in &bloque {
                wav.write_sample(m)?;
            }
        }
        guardar(transcriptor.escuchar(&bloque)?)?;
        let nuevo = transcriptor.parcial();
        if nuevo != *parcial {
            avisar(Aviso::Parcial(*pista, nuevo.clone()));
            *parcial = nuevo;
        }
    }
    for (_, transcriptor, wav, _) in pistas {
        guardar(transcriptor.terminar()?)?;
        if let Some(wav) = wav {
            wav.finalize()?;
        }
    }
    Ok(())
}

/// La carpeta de Emily: la que contiene a `dist/`, donde queda el .exe.
#[must_use]
pub fn carpeta() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.to_path_buf()))
        .unwrap_or_else(|| ".".into())
}

impl Opciones {
    /// Los valores de siempre. Los nombres salen de `nombres.txt`, uno por línea, si existe.
    #[must_use]
    pub fn por_defecto() -> Opciones {
        let base = carpeta();
        let nombres = std::fs::read_to_string(base.join("nombres.txt")).unwrap_or_default();
        Opciones {
            salida: base.join("transcripciones").join(windows::fecha_para_archivo() + ".txt"),
            idioma: "auto".into(),
            nombres: nombres.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
            apps: audio::APPS_DE_REUNION.iter().map(ToString::to_string).collect(),
            modelos: base.join("../tinyasr/models"),
            huella: base.join("modelos/voxceleb_CAM++.onnx"),
            wav: None,
        }
    }
}
