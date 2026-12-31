//! Donna en la terminal.

use std::sync::mpsc;
use std::time::Duration;

use donna::Res;
use donna::audio::{self, Estado};
use donna::motor::{Aviso, Motor, Opciones};

const AYUDA: &str = "\
Uso: donna-cli [opciones]    Transcribe hasta que presiones Enter
     donna-cli microfono     Muestra qué apps tienen abierto el micrófono

  --salida ARCHIVO   Transcripción nueva (por defecto, <fecha>.txt en la carpeta elegida)
  --idioma auto|es|en  Idioma; auto lo reconoce en cada frase (por defecto, auto)
  --nombres A,B      Nombres, apodos o términos que debe reconocer mejor
  --apps A,B         Apps que activan el micrófono (por defecto, Teams y Chrome)
  --microfono auto|abierto  Solo en reuniones, o siempre (por defecto, lo elegido en la barrita)
  --modelos CARPETA  Modelos de tinyasr (por defecto, ../tinyasr/models)
  --huella ARCHIVO   Modelo de huella de voz (por defecto, modelos/voxceleb_CAM++.onnx)
  --segundos N       Termina solo después de N segundos
  --wav PREFIJO      Guarda también el audio: PREFIJO-compu.wav y PREFIJO-microfono.wav";

fn lista(texto: &str) -> Vec<String> {
    texto.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect()
}

fn leer_opciones(mut args: impl Iterator<Item = String>) -> Res<(Opciones, Option<u64>)> {
    let mut o = Opciones::por_defecto();
    let mut segundos = None;
    while let Some(opcion) = args.next() {
        let mut valor = || args.next().ok_or(format!("falta el valor de {opcion}"));
        match opcion.as_str() {
            "--salida" => o.salida = valor()?.into(),
            "--idioma" => o.idioma = valor()?,
            "--nombres" => o.nombres = lista(&valor()?),
            "--apps" => o.apps = lista(&valor()?),
            "--microfono" => {
                o.microfono_abierto = match valor()?.as_str() {
                    "auto" => false,
                    "abierto" => true,
                    otro => return Err(format!("--microfono es auto o abierto, no {otro}").into()),
                }
            }
            "--modelos" => o.modelos = valor()?.into(),
            "--huella" => o.huella = valor()?.into(),
            "--segundos" => segundos = Some(valor()?.parse()?),
            "--wav" => o.wav = Some(valor()?),
            _ => return Err(format!("no conozco la opción {opcion}\n\n{AYUDA}").into()),
        }
    }
    Ok((o, segundos))
}

fn mostrar_microfonos() -> Res<()> {
    windows_core::init_mta()?;
    let usos = audio::apps_con_microfono(&wasapi::DeviceEnumerator::new()?)?;
    if usos.is_empty() {
        println!("Ninguna app tiene abierto el micrófono.");
    }
    for u in usos {
        println!("{} usa {}", u.app, u.dispositivo.get_friendlyname()?);
    }
    Ok(())
}

fn transcribir(o: Opciones, segundos: Option<u64>) -> Res<()> {
    let (tx, rx) = mpsc::channel();
    let motor = Motor::iniciar(o, move |a| drop(tx.send(a)));
    std::thread::spawn(move || {
        match segundos {
            Some(s) => std::thread::sleep(Duration::from_secs(s)),
            None => drop(std::io::stdin().read_line(&mut String::new())),
        }
        motor.detener();
    });
    for aviso in rx {
        match aviso {
            Aviso::Escuchando if segundos.is_none() => eprintln!("Transcribiendo. Presiona Enter para terminar."),
            Aviso::Escuchando => eprintln!("Transcribiendo."),
            Aviso::Estado(p, Estado::Escuchando { dispositivo, app }) => {
                eprintln!("{p:?}: {dispositivo}{}", app.map_or_else(String::new, |a| format!(" (lo abrió {a})")));
            }
            Aviso::Estado(p, estado) => eprintln!("{p:?}: {estado:?}"),
            Aviso::Problema(p, Some(problema)) => eprintln!("{p:?}: {problema:?}"),
            Aviso::Problema(p, None) => eprintln!("{p:?}: el texto ya va bien"),
            Aviso::Linea(l) => println!("{l}"),
            Aviso::Parcial(..) => {}
            Aviso::Fin(r) => {
                eprintln!("Guardado en {}", r?.display());
                break;
            }
        }
    }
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
        _ => {
            let (o, segundos) = leer_opciones(args)?;
            transcribir(o, segundos)
        }
    }
}
