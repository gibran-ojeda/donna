//! Pasa el audio por tinyasr y arma líneas con el texto final.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Instant;

use tinyasr::{Event, Files, Models, Options, Session, Word};

use crate::audio::Res;

pub fn cargar_modelos(carpeta: &Path) -> Res<Models> {
    let leer = |nombre: &str| -> Res<Vec<u8>> {
        let ruta = carpeta.join(nombre);
        let archivo = File::open(&ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
        let mut datos = Vec::new();
        flate2::read::GzDecoder::new(archivo).read_to_end(&mut datos)?;
        Ok(datos)
    };
    let (asr, vad) = (leer("en-es-it-pt.tzf.gz")?, leer("silero_vad.onnx.gz")?);
    let mut modelos = Models::load(Files { asr: &asr, vad: &vad })?;
    modelos.set_threads(4);
    Ok(modelos)
}

/// Junta palabras en frases: `[00:01:05] Yo: Texto.`
struct Frases {
    quien: &'static str,
    abierta: String,
    inicio: f32,
}

impl Frases {
    fn agregar(&mut self, palabras: &[Word]) -> Vec<String> {
        let mut lineas = Vec::new();
        for p in palabras {
            if self.abierta.is_empty() {
                self.inicio = p.start;
            } else if !p.join {
                self.abierta.push(' ');
            }
            self.abierta.push_str(&p.text);
            if p.text.ends_with(['.', '?', '!', '…']) {
                lineas.extend(self.cerrar());
            }
        }
        lineas
    }

    fn cerrar(&mut self) -> Option<String> {
        if self.abierta.is_empty() {
            return None;
        }
        let s = self.inicio as u64;
        let texto = std::mem::take(&mut self.abierta);
        Some(format!("[{:02}:{:02}:{:02}] {}: {texto}", s / 3600, s / 60 % 60, s % 60, self.quien))
    }
}

pub struct Transcriptor<'m> {
    sesion: Session<'m>,
    frases: Frases,
}

impl<'m> Transcriptor<'m> {
    pub fn nuevo(modelos: &'m Models, idioma: &str, quien: &'static str, nombres: &[String]) -> Res<Self> {
        let reloj = Instant::now();
        let opciones = Options {
            clock: Some(Box::new(move || reloj.elapsed().as_secs_f64())),
            ..Default::default()
        };
        let mut sesion = Session::new(modelos, idioma, opciones)?;
        let nombres: Vec<&str> = nombres.iter().map(String::as_str).collect();
        sesion.set_context_phrases(&nombres, tinyasr::DEFAULT_CONTEXT_SCORE);
        Ok(Self {
            sesion,
            frases: Frases { quien, abierta: String::new(), inicio: 0.0 },
        })
    }

    /// Devuelve las frases que quedaron completas con este audio.
    pub fn escuchar(&mut self, audio: &[f32]) -> Vec<String> {
        let eventos = self.sesion.push(audio);
        self.lineas(eventos)
    }

    pub fn terminar(mut self) -> Vec<String> {
        let eventos = self.sesion.finish();
        let mut lineas = self.lineas(eventos);
        lineas.extend(self.frases.cerrar());
        lineas
    }

    fn lineas(&mut self, eventos: Vec<Event>) -> Vec<String> {
        let mut lineas = Vec::new();
        for e in eventos {
            if let Event::Commit(palabras) = e {
                lineas.extend(self.frases.agregar(&palabras));
            }
        }
        lineas
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_linea_por_frase() {
        let p = |t: &str, s: f32| Word { text: t.into(), start: s, end: s, join: false };
        let mut f = Frases { quien: "Yo", abierta: String::new(), inicio: 0.0 };
        let lineas = f.agregar(&[p("Hola", 3661.0), p("Gibs.", 3662.0), p("Sigue", 3663.0)]);
        assert_eq!(lineas, ["[01:01:01] Yo: Hola Gibs."]);
        assert!(f.agregar(&[p("esto", 3664.0)]).is_empty());
        assert_eq!(f.cerrar().as_deref(), Some("[01:01:03] Yo: Sigue esto"));
        assert_eq!(f.cerrar(), None);
    }

    /// Para medir la calidad: EMILY_WAV=voz.wav (mono, 16 kHz) y `pruebas.exe --ignored --nocapture`.
    #[test]
    #[ignore = "necesita los modelos y un WAV"]
    fn transcribe_un_wav() {
        let mut wav = hound::WavReader::open(std::env::var("EMILY_WAV").unwrap()).unwrap();
        assert_eq!((wav.spec().channels, wav.spec().sample_rate), (1, crate::audio::HZ));
        let audio: Vec<f32> = match wav.spec().sample_format {
            hound::SampleFormat::Float => wav.samples::<f32>().map(Result::unwrap).collect(),
            hound::SampleFormat::Int => wav.samples::<i16>().map(|m| m.unwrap() as f32 / 32768.0).collect(),
        };
        let modelos = cargar_modelos(Path::new("../tinyasr/models")).unwrap();
        let pico = audio.iter().fold(0f32, |p, m| p.max(m.abs()));
        for (caso, ganancia, nombres) in [
            ("original", 1.0, vec![]),
            ("original con nombres", 1.0, vec!["Gibran".to_string()]),
            ("a volumen normal", 0.5 / pico, vec![]),
        ] {
            let reloj = Instant::now();
            let mut t = Transcriptor::nuevo(&modelos, "es", "Voz", &nombres).unwrap();
            let mut lineas = Vec::new();
            for bloque in audio.chunks(1600) {
                let bloque: Vec<f32> = bloque.iter().map(|m| m * ganancia).collect();
                lineas.extend(t.escuchar(&bloque));
            }
            lineas.extend(t.terminar());
            println!("== {caso} (pico {:.3}), {:.1?}", pico * ganancia, reloj.elapsed());
            println!("{}", lineas.join("\n"));
        }
    }
}
