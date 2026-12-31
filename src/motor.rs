//! Une captura, modelo y archivo en segundo plano. Lo usan la barrita y la terminal.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use crate::ajustes::Ajustes;
use crate::audio::{self, Estado, Fuente};
use crate::juntas::Juntas;
use crate::ritmo::Ganancia;
use crate::transcribir::{self, Quien, Transcriptor};
use crate::{HZ, Res, carpeta, windows};

pub struct Opciones {
    pub salida: PathBuf,
    /// "es", "en" o "auto".
    pub idioma: String,
    pub nombres: Vec<String>,
    /// Apps que activan el micrófono.
    pub apps: Vec<String>,
    /// Escucha el micrófono siempre, y separa las voces que capte.
    pub microfono_abierto: bool,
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

/// La grabación sigue, pero el texto no va bien.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problema {
    /// Se oye voz y no sale texto en ningún idioma.
    SinTexto,
    /// La compu no alcanza a transcribir al paso de la voz. No se pierde nada.
    Atraso,
}

pub enum Aviso {
    /// Los modelos ya cargaron y empezó la captura.
    Escuchando,
    Estado(Pista, Estado),
    /// Empezó un problema en esa pista, o se quitó.
    Problema(Pista, Option<Problema>),
    /// Una frase final, ya guardada en el archivo.
    Linea(String),
    /// Lo que se va oyendo; reemplaza al parcial anterior de esa pista.
    Parcial(Pista, String),
    /// Terminó; con el archivo guardado o el error.
    Fin(Result<PathBuf, String>),
}

/// Cuánto se puede subir cada pista. El silencio de la compu es perfecto; el del micrófono
/// trae ruido del cuarto, y subirlo de más lo convertiría en voz falsa.
const GANANCIA_COMPU: f32 = 10_000.0;
const GANANCIA_MICROFONO: f32 = 20.0;
/// Retraso del texto que ya amerita avisar.
const ATRASO: Duration = Duration::from_secs(10);

/// Una transcripción en marcha.
pub struct Motor {
    seguir: Arc<AtomicBool>,
    niveles: Arc<[AtomicU32; 2]>,
    microfono_abierto: Arc<AtomicBool>,
}

impl Motor {
    pub fn iniciar(opciones: Opciones, avisar: impl Fn(Aviso) + Send + Sync + 'static) -> Motor {
        let motor = Motor {
            seguir: Arc::new(AtomicBool::new(true)),
            niveles: Arc::default(),
            microfono_abierto: Arc::new(AtomicBool::new(opciones.microfono_abierto)),
        };
        let (seguir, niveles, abierto) = (motor.seguir.clone(), motor.niveles.clone(), motor.microfono_abierto.clone());
        thread::spawn(move || {
            let avisar = Arc::new(avisar);
            // Un error de programación aquí dejaría la barra grabando sin escribir nada: mejor que se vea.
            let r = catch_unwind(AssertUnwindSafe(|| trabajar(opciones, &seguir, &niveles, &abierto, &avisar)))
                .unwrap_or_else(|_| Err("Donna falló por dentro; lo que ya estaba escrito quedó guardado".into()));
            seguir.store(false, Relaxed); // si falló, que también paren las capturas
            avisar(Aviso::Fin(r.map_err(|e| e.to_string())));
        });
        motor
    }

    /// Pide terminar; `Aviso::Fin` llega cuando todo quedó guardado.
    pub fn detener(&self) {
        self.seguir.store(false, Relaxed);
    }

    /// Cambia el modo del micrófono sin detener la grabación.
    pub fn abrir_microfono(&self, abierto: bool) {
        self.microfono_abierto.store(abierto, Relaxed);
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

fn buscar_problema(transcriptor: &Transcriptor, retraso: Duration) -> Option<Problema> {
    if transcriptor.sin_texto() { Some(Problema::SinTexto) } else { (retraso > ATRASO).then_some(Problema::Atraso) }
}

fn trabajar(
    o: Opciones,
    seguir: &Arc<AtomicBool>,
    niveles: &Arc<[AtomicU32; 2]>,
    abierto: &Arc<AtomicBool>,
    avisar: &Arc<impl Fn(Aviso) + Send + Sync + 'static>,
) -> Res<PathBuf> {
    let modelos = transcribir::cargar_modelos(&o.modelos, &o.huella)?;
    let en_curso = Juntas::empezar(&o.salida)?;
    let mut archivo = OpenOptions::new().create_new(true).write(true).open(&o.salida)?;

    let (tx, rx) = mpsc::channel();
    let inicio = Instant::now();
    let personas = Rc::default();
    let mut pistas = Vec::new();
    for (pista, fuente, maxima, quien, nombre) in [
        (Pista::Compu, Fuente::Compu, GANANCIA_COMPU, Quien::Reunion, "compu"),
        (
            Pista::Microfono,
            Fuente::Microfono { apps: o.apps, abierto: abierto.clone() },
            GANANCIA_MICROFONO,
            Quien::Yo,
            "microfono",
        ),
    ] {
        let wav = o.wav.as_ref().map(|p| crear_wav(format!("{p}-{nombre}.wav"))).transpose()?;
        let transcriptor = Transcriptor::nuevo(&modelos, &o.idioma, quien, Rc::clone(&personas), &o.nombres)?;
        pistas.push((pista, transcriptor, wav, String::new(), None));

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
                    seguir.load(Relaxed)
                        && (bloque.is_empty() || tx.send((pista as usize, Instant::now(), bloque)).is_ok())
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
    for (n, llegada, bloque) in rx {
        let (pista, transcriptor, wav, parcial, problema) = &mut pistas[n];
        if let Some(wav) = wav {
            for &m in &bloque {
                wav.write_sample(m)?;
            }
        }
        if *pista == Pista::Microfono {
            transcriptor.cambiar_quien(if abierto.load(Relaxed) { Quien::Cuarto } else { Quien::Yo });
        }
        guardar(transcriptor.escuchar(&bloque)?)?;
        let nuevo = transcriptor.parcial();
        if nuevo != *parcial {
            avisar(Aviso::Parcial(*pista, nuevo.clone()));
            *parcial = nuevo;
        }
        let ahora = buscar_problema(transcriptor, llegada.elapsed());
        if ahora != *problema {
            avisar(Aviso::Problema(*pista, ahora));
            *problema = ahora;
        }
    }
    for (_, transcriptor, wav, ..) in pistas {
        guardar(transcriptor.terminar()?)?;
        if let Some(wav) = wav {
            wav.finalize()?;
        }
    }
    drop(archivo);
    en_curso.terminar()
}

impl Opciones {
    /// Lo que está en los ajustes y, para lo demás, los valores de siempre. Los nombres salen de `nombres.txt`, uno por línea, si existe.
    #[must_use]
    pub fn por_defecto() -> Opciones {
        let base = carpeta();
        let ajustes = Ajustes::cargar();
        // Junto al .exe si viene empaquetada; si no, donde los deja el README.
        let juntos = std::env::current_exe().unwrap_or_default().with_file_name("modelos");
        let (modelos, huella) = if juntos.is_dir() {
            (juntos.clone(), juntos)
        } else {
            (base.join("../tinyasr/models"), base.join("modelos"))
        };
        let nombres = std::fs::read_to_string(base.join("nombres.txt")).unwrap_or_default();
        Opciones {
            salida: ajustes.transcripciones().join(windows::fecha_para_archivo() + ".txt"),
            idioma: "auto".into(),
            nombres: nombres.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(),
            apps: audio::APPS_DE_REUNION.iter().map(ToString::to_string).collect(),
            microfono_abierto: ajustes.microfono_abierto,
            modelos,
            huella: huella.join("voxceleb_CAM++.onnx"),
            wav: None,
        }
    }
}
