//! Pasa el audio por tinyasr y arma líneas con el texto final.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::Instant;

use tinyasr::{Event, Files, Models, Options, Session, Word, lid};

use crate::audio::{HZ, Res};

/// Muestras en un segundo de audio.
const SEGUNDO: usize = HZ as usize;

/// Idiomas entre los que elige `auto`.
const IDIOMAS: [&str; 2] = ["es", "en"];
/// Voz que hace falta para reconocer el idioma, y cada cuánto se revisa si ya la hay.
const VOZ_MINIMA: usize = SEGUNDO * 3 / 2;
const REVISAR_IDIOMA: usize = SEGUNDO / 2;
/// Seguridad mínima para cambiar de idioma.
const SEGURIDAD: f32 = 0.8;
/// Con esta voz ya no se insiste: se queda el idioma actual hasta la siguiente frase.
const VOZ_MAXIMA: usize = SEGUNDO * 6;

pub struct Modelos {
    voz: Models,
    idioma: lid::Model,
}

pub fn cargar_modelos(carpeta: &Path) -> Res<Modelos> {
    let leer = |nombre: &str| -> Res<Vec<u8>> {
        let ruta = carpeta.join(nombre);
        let archivo = File::open(&ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
        let mut datos = Vec::new();
        flate2::read::GzDecoder::new(archivo).read_to_end(&mut datos)?;
        Ok(datos)
    };
    let (asr, vad) = (leer("en-es-it-pt.tzf.gz")?, leer("silero_vad.onnx.gz")?);
    let mut voz = Models::load(Files { asr: &asr, vad: &vad })?;
    voz.set_threads(4);
    let mut idioma = lid::Model::from_bytes(&leer("tinylid.bin.gz")?)?;
    idioma.set_vad(&vad)?;
    idioma.set_threads(4);
    Ok(Modelos { voz, idioma })
}

#[expect(clippy::cast_precision_loss, reason = "a f32 le sobra precisión para mostrar segundos de una reunión")]
fn a_segundos(muestras: usize) -> f32 {
    muestras as f32 / SEGUNDO as f32
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "el valor se limita a cero o más, y el redondeo es menor que un bloque de audio"
)]
fn a_muestras(segundos: f32) -> usize {
    (segundos.max(0.0) * SEGUNDO as f32) as usize
}

/// El más probable de `IDIOMAS` y su seguridad frente a los demás de la lista (0 a 1).
/// `lid::Model::detect` no sirve aquí: su probabilidad también cuenta los idiomas de fuera.
fn reconocer(modelo: &lid::Model, voz: &[f32]) -> (&'static str, f32) {
    let todos = modelo.predict_parallel(voz, lid::Mode::Fast);
    let p = IDIOMAS.map(|i| modelo.languages().iter().position(|l| l == i).map_or(0.0, |n| todos[n]));
    let mejor = usize::from(p[1] > p[0]);
    (IDIOMAS[mejor], p[mejor] / (p[0] + p[1]).max(f32::MIN_POSITIVE))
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
        let s = a_muestras(self.inicio) / SEGUNDO;
        let texto = std::mem::take(&mut self.abierta);
        Some(format!("[{:02}:{:02}:{:02}] {}: {texto}", s / 3600, s / 60 % 60, s % 60, self.quien))
    }
}

pub struct Transcriptor<'m> {
    modelos: &'m Modelos,
    sesion: Session<'m>,
    /// Segundo de la grabación en que empezó la sesión actual.
    base: f32,
    nombres: Vec<String>,
    frases: Frases,
    parcial: String,
    auto: Option<Turno>,
}

/// Audio de la frase en curso, para reconocer su idioma y repetirla si no era el actual.
#[derive(Default)]
struct Turno {
    audio: Vec<f32>,
    /// Muestra de la grabación en que empieza `audio`.
    desde: usize,
    sin_revisar: usize,
    resuelto: bool,
}

impl Turno {
    fn recortar(&mut self, hasta: usize) {
        let n = hasta.saturating_sub(self.desde).min(self.audio.len());
        self.audio.drain(..n);
        self.desde += n;
    }
}

fn abrir_sesion<'m>(modelos: &'m Modelos, idioma: &str, nombres: &[String]) -> Res<Session<'m>> {
    let reloj = Instant::now();
    let opciones = Options { clock: Some(Box::new(move || reloj.elapsed().as_secs_f64())), ..Default::default() };
    let mut sesion = Session::new(&modelos.voz, idioma, opciones)?;
    let nombres: Vec<&str> = nombres.iter().map(String::as_str).collect();
    sesion.set_context_phrases(&nombres, tinyasr::DEFAULT_CONTEXT_SCORE);
    Ok(sesion)
}

impl<'m> Transcriptor<'m> {
    /// `idioma`: "es", "en", o "auto" para reconocerlo en cada frase.
    pub fn nuevo(modelos: &'m Modelos, idioma: &str, quien: &'static str, nombres: &[String]) -> Res<Self> {
        let auto = idioma == "auto";
        Ok(Self {
            modelos,
            sesion: abrir_sesion(modelos, if auto { IDIOMAS[0] } else { idioma }, nombres)?,
            base: 0.0,
            nombres: nombres.to_vec(),
            frases: Frases { quien, abierta: String::new(), inicio: 0.0 },
            parcial: String::new(),
            auto: auto.then(Turno::default),
        })
    }

    /// Lo que se va oyendo y todavía puede cambiar.
    #[must_use]
    pub fn parcial(&self) -> String {
        let partes = [self.frases.abierta.as_str(), self.parcial.as_str()];
        partes.into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// Devuelve las frases que quedaron completas con este audio.
    pub fn escuchar(&mut self, audio: &[f32]) -> Res<Vec<String>> {
        if let Some(t) = &mut self.auto {
            t.audio.extend_from_slice(audio);
            t.sin_revisar += audio.len();
        }
        let eventos = self.sesion.push(audio);
        let mut lineas = self.lineas(eventos);
        lineas.extend(self.revisar_idioma()?);
        Ok(lineas)
    }

    #[must_use]
    pub fn terminar(mut self) -> Vec<String> {
        let eventos = self.sesion.finish();
        let mut lineas = self.lineas(eventos);
        lineas.extend(self.frases.cerrar());
        lineas
    }

    /// Si la frase en curso está en otro idioma, la repite desde el principio en una sesión nueva.
    fn revisar_idioma(&mut self) -> Res<Vec<String>> {
        let Some(t) = &mut self.auto else { return Ok(Vec::new()) };
        if t.resuelto || t.sin_revisar < REVISAR_IDIOMA {
            return Ok(Vec::new());
        }
        t.sin_revisar = 0;
        let voz = self.modelos.idioma.speech(&t.audio).unwrap_or_default();
        if voz.is_empty() {
            // Puro silencio: basta con guardar el último segundo, por si ahí arranca la voz.
            t.recortar((t.desde + t.audio.len()).saturating_sub(SEGUNDO));
            return Ok(Vec::new());
        }
        if voz.len() < VOZ_MINIMA {
            return Ok(Vec::new());
        }
        let (idioma, seguridad) = reconocer(&self.modelos.idioma, &voz);
        t.resuelto = seguridad >= SEGURIDAD || voz.len() >= VOZ_MAXIMA;
        if seguridad < SEGURIDAD || idioma == self.sesion.lang() {
            return Ok(Vec::new());
        }
        let (audio, desde) = (t.audio.clone(), t.desde);
        self.sesion = abrir_sesion(self.modelos, idioma, &self.nombres)?;
        self.base = a_segundos(desde);
        self.parcial.clear();
        let mut lineas: Vec<String> = self.frases.cerrar().into_iter().collect();
        let eventos = self.sesion.push(&audio);
        lineas.extend(self.lineas(eventos));
        Ok(lineas)
    }

    fn lineas(&mut self, eventos: Vec<Event>) -> Vec<String> {
        let mut lineas = Vec::new();
        for e in eventos {
            match e {
                Event::Commit(mut palabras) => {
                    for p in &mut palabras {
                        p.start += self.base;
                        p.end += self.base;
                    }
                    lineas.extend(self.frases.agregar(&palabras));
                    if let (Some(t), Some(ultima)) = (&mut self.auto, palabras.last()) {
                        t.recortar(a_muestras(ultima.end));
                        // Terminó la frase: la siguiente puede venir en otro idioma.
                        if self.frases.abierta.is_empty() {
                            t.resuelto = false;
                        }
                    }
                }
                Event::Partial { open, tail } => {
                    self.parcial.clear();
                    for p in open.iter().chain(&tail) {
                        if !p.join && !self.parcial.is_empty() {
                            self.parcial.push(' ');
                        }
                        self.parcial.push_str(&p.text);
                    }
                }
                _ => {}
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
        let lineas = f.agregar(&[p("Hola", 3661.0), p("a todos.", 3662.0), p("Sigue", 3663.0)]);
        assert_eq!(lineas, ["[01:01:01] Yo: Hola a todos."]);
        assert_eq!(f.agregar(&[p("esto", 3664.0)]), Vec::<String>::new());
        assert_eq!(f.cerrar().as_deref(), Some("[01:01:03] Yo: Sigue esto"));
        assert_eq!(f.cerrar(), None);
    }

    /// Para medir la calidad: `EMILY_WAV=voz.wav` (mono, 16 kHz) y `pruebas.exe --ignored --nocapture`.
    #[test]
    #[ignore = "necesita los modelos y un WAV"]
    fn transcribe_un_wav() {
        let mut wav = hound::WavReader::open(std::env::var("EMILY_WAV").unwrap()).unwrap();
        assert_eq!((wav.spec().channels, wav.spec().sample_rate), (1, HZ));
        let audio: Vec<f32> = match wav.spec().sample_format {
            hound::SampleFormat::Float => wav.samples::<f32>().map(Result::unwrap).collect(),
            hound::SampleFormat::Int => wav.samples::<i16>().map(|m| f32::from(m.unwrap()) / 32768.0).collect(),
        };
        let modelos = cargar_modelos(Path::new("../tinyasr/models")).unwrap();
        for idioma in ["es", "auto"] {
            let reloj = Instant::now();
            let mut t = Transcriptor::nuevo(&modelos, idioma, "Voz", &[]).unwrap();
            let mut lineas = Vec::new();
            for bloque in audio.chunks(160) {
                lineas.extend(t.escuchar(bloque).unwrap());
            }
            lineas.extend(t.terminar());
            println!("== {idioma}: {:.1} s de audio en {:.1?}", a_segundos(audio.len()), reloj.elapsed());
            println!("{}", lineas.join("\n"));
        }
    }
}
