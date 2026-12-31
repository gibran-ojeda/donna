//! Emily: escucha la compu y el micrófono, transcribe y guarda en tiempo real.

mod audio;
mod transcribir;

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use audio::{Fuente, HZ, Res};
use transcribir::Transcriptor;

const AYUDA: &str = "\
Uso: emily [opciones]        Transcribe hasta que presiones Enter
     emily microfono         Muestra qué apps tienen abierto el micrófono

  --salida ARCHIVO   Transcripción nueva (por defecto, transcripciones/<hora>.txt)
  --idioma es|en     Idioma de la reunión (por defecto, es)
  --nombres A,B      Nombres, apodos o términos que debe reconocer mejor
  --apps A,B         Apps que activan el micrófono (por defecto, Teams y Chrome)
  --modelos CARPETA  Modelos de tinyasr (por defecto, ../tinyasr/models)
  --segundos N       Termina solo después de N segundos
  --wav PREFIJO      Guarda también el audio: PREFIJO-compu.wav y PREFIJO-microfono.wav";

struct Opciones {
    salida: PathBuf,
    idioma: String,
    nombres: Vec<String>,
    apps: Vec<String>,
    modelos: PathBuf,
    segundos: Option<u64>,
    wav: Option<String>,
}

fn lista(texto: &str) -> Vec<String> {
    texto.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
}

fn leer_opciones(mut args: impl Iterator<Item = String>) -> Res<Opciones> {
    let ahora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_secs();
    let mut o = Opciones {
        salida: format!("transcripciones/{ahora}.txt").into(),
        idioma: "es".into(),
        nombres: Vec::new(),
        apps: audio::APPS_DE_REUNION.iter().map(|a| a.to_string()).collect(),
        modelos: "../tinyasr/models".into(),
        segundos: None,
        wav: None,
    };
    while let Some(opcion) = args.next() {
        let mut valor = || args.next().ok_or(format!("falta el valor de {opcion}"));
        match opcion.as_str() {
            "--salida" => o.salida = valor()?.into(),
            "--idioma" => o.idioma = valor()?,
            "--nombres" => o.nombres = lista(&valor()?),
            "--apps" => o.apps = lista(&valor()?),
            "--modelos" => o.modelos = valor()?.into(),
            "--segundos" => o.segundos = Some(valor()?.parse()?),
            "--wav" => o.wav = Some(valor()?),
            _ => return Err(format!("no conozco la opción {opcion}\n\n{AYUDA}").into()),
        }
    }
    Ok(o)
}

type Wav = hound::WavWriter<std::io::BufWriter<File>>;

fn crear_wav(ruta: String) -> Res<Wav> {
    let formato = hound::WavSpec {
        channels: 1,
        sample_rate: HZ,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    Ok(Wav::create(ruta, formato)?)
}

fn mostrar_microfonos() -> Res<()> {
    let _com = windows_core::init_mta()?;
    let usos = audio::apps_con_microfono(&wasapi::DeviceEnumerator::new()?)?;
    if usos.is_empty() {
        println!("Ninguna app tiene abierto el micrófono.");
    }
    for u in usos {
        println!("{} usa {}", u.app, u.dispositivo.get_friendlyname()?);
    }
    Ok(())
}

fn transcribir_en_vivo(o: Opciones) -> Res<()> {
    let modelos = transcribir::cargar_modelos(&o.modelos)?;
    if let Some(carpeta) = o.salida.parent() {
        std::fs::create_dir_all(carpeta)?;
    }
    let mut archivo = OpenOptions::new().create_new(true).write(true).open(&o.salida)?;

    let mut pistas = Vec::new();
    for (fuente, quien, nombre) in [(Fuente::Compu, "Reunión", "compu"), (Fuente::Microfono { apps: o.apps }, "Yo", "microfono")] {
        let wav = o.wav.as_ref().map(|p| crear_wav(format!("{p}-{nombre}.wav"))).transpose()?;
        pistas.push((fuente, Transcriptor::nuevo(&modelos, &o.idioma, quien, &o.nombres)?, wav));
    }

    let seguir = Arc::new(AtomicBool::new(true));
    let (tx, rx) = mpsc::channel();
    let inicio = Instant::now();
    for (n, (fuente, ..)) in pistas.iter().enumerate() {
        let (fuente, tx, seguir) = (fuente.clone(), tx.clone(), seguir.clone());
        thread::spawn(move || {
            let r = audio::capturar(&fuente, inicio, |bloque| {
                seguir.load(Relaxed) && (bloque.is_empty() || tx.send((n, bloque)).is_ok())
            });
            if let Err(e) = r {
                eprintln!("{fuente:?}: {e}");
            }
        });
    }
    drop(tx); // al terminar las capturas se cierra el canal

    let segundos = o.segundos;
    thread::spawn(move || {
        match segundos {
            Some(s) => thread::sleep(Duration::from_secs(s)),
            None => drop(std::io::stdin().read_line(&mut String::new())),
        }
        seguir.store(false, Relaxed);
    });
    match segundos {
        Some(s) => eprintln!("Transcribiendo {s} segundos."),
        None => eprintln!("Transcribiendo. Presiona Enter para terminar."),
    }

    let mut guardar = |lineas: Vec<String>| -> Res<()> {
        for linea in lineas {
            println!("{linea}");
            writeln!(archivo, "{linea}")?;
        }
        Ok(archivo.flush()?)
    };
    for (n, bloque) in rx {
        let (_, transcriptor, wav) = &mut pistas[n];
        if let Some(wav) = wav {
            for &m in &bloque {
                wav.write_sample(m)?;
            }
        }
        guardar(transcriptor.escuchar(&bloque))?;
    }
    for (_, transcriptor, wav) in pistas {
        guardar(transcriptor.terminar())?;
        if let Some(wav) = wav {
            wav.finalize()?;
        }
    }
    eprintln!("Guardado en {}", o.salida.display());
    Ok(())
}

fn main() -> Res<()> {
    let mut args = std::env::args().skip(1).peekable();
    match args.peek().map(String::as_str) {
        Some("microfono") => mostrar_microfonos(),
        Some("--ayuda" | "--help" | "-h") => {
            println!("{AYUDA}");
            Ok(())
        }
        _ => transcribir_en_vivo(leer_opciones(args)?),
    }
}
