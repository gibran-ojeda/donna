//! Pasa el audio por tinyasr y arma líneas con el texto final.

use std::cell::RefCell;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use tinyasr::{Event, Files, Models, Options, Session, Word, lid};

use crate::huella::Huellas;
pub use crate::huella::Personas;
use crate::{HZ, Res};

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
/// Audio que se guarda para reconocer a quien dijo una frase: de sobra para la frase y la espera del modelo.
const MEMORIA: usize = SEGUNDO * 30;

pub struct Modelos {
    voz: Models,
    idioma: lid::Model,
    huellas: Huellas,
}

/// `carpeta` tiene los modelos de tinyasr; `huella` es el archivo de CAM++.
pub fn cargar_modelos(carpeta: &Path, huella: &Path) -> Res<Modelos> {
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
    Ok(Modelos { voz, idioma, huellas: Huellas::cargar(huella)? })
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

/// De quién es la voz de una pista.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quien {
    Yo,
    /// Los demás, que se distinguen por su voz.
    Reunion,
    /// Quienes estén cerca del micrófono; también se distinguen por su voz.
    Cuarto,
}

impl Quien {
    /// Cómo se le dice a una voz que no se pudo distinguir.
    #[must_use]
    pub fn nombre(self) -> &'static str {
        match self {
            Self::Yo => "Yo",
            Self::Reunion => "Reunión",
            Self::Cuarto => "Micrófono",
        }
    }
}

#[derive(Debug, PartialEq)]
struct Frase {
    inicio: f32,
    fin: f32,
    texto: String,
}

impl Frase {
    /// `[00:01:05] Yo: Texto.`
    fn linea(&self, quien: &str) -> String {
        let s = a_muestras(self.inicio) / SEGUNDO;
        format!("[{:02}:{:02}:{:02}] {quien}: {}", s / 3600, s / 60 % 60, s % 60, self.texto)
    }
}

/// Junta palabras en frases.
#[derive(Default)]
struct Frases {
    abierta: String,
    inicio: f32,
    fin: f32,
}

impl Frases {
    fn agregar(&mut self, palabras: &[Word]) -> Vec<Frase> {
        let mut frases = Vec::new();
        for p in palabras {
            if self.abierta.is_empty() {
                self.inicio = p.start;
            } else if !p.join {
                self.abierta.push(' ');
            }
            self.abierta.push_str(&p.text);
            self.fin = p.end;
            if p.text.ends_with(['.', '?', '!', '…']) {
                frases.extend(self.cerrar());
            }
        }
        frases
    }

    fn cerrar(&mut self) -> Option<Frase> {
        if self.abierta.is_empty() {
            return None;
        }
        Some(Frase { inicio: self.inicio, fin: self.fin, texto: std::mem::take(&mut self.abierta) })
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
    quien: Quien,
    personas: Rc<RefCell<Personas>>,
    /// Audio reciente, para reconocer quién dijo cada frase.
    cinta: Cinta,
}

/// Un tramo seguido de la grabación.
#[derive(Default)]
struct Cinta {
    audio: Vec<f32>,
    /// Muestra de la grabación en que empieza `audio`.
    desde: usize,
}

impl Cinta {
    fn fin(&self) -> usize {
        self.desde + self.audio.len()
    }

    /// Olvida lo anterior a la muestra `hasta`.
    fn recortar(&mut self, hasta: usize) {
        let n = hasta.saturating_sub(self.desde).min(self.audio.len());
        self.audio.drain(..n);
        self.desde += n;
    }

    /// Lo que quede en la cinta entre dos muestras de la grabación.
    fn tramo(&self, inicio: usize, fin: usize) -> &[f32] {
        let fin = fin.saturating_sub(self.desde).min(self.audio.len());
        &self.audio[inicio.saturating_sub(self.desde).min(fin)..fin]
    }
}

/// Audio de la frase en curso, para reconocer su idioma y repetirla si no era el actual.
#[derive(Default)]
struct Turno {
    cinta: Cinta,
    sin_revisar: usize,
    resuelto: bool,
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
    /// `personas` se comparte entre las pistas, para que cada número sea de una sola persona.
    pub fn nuevo(
        modelos: &'m Modelos,
        idioma: &str,
        quien: Quien,
        personas: Rc<RefCell<Personas>>,
        nombres: &[String],
    ) -> Res<Self> {
        let auto = idioma == "auto";
        Ok(Self {
            modelos,
            sesion: abrir_sesion(modelos, if auto { IDIOMAS[0] } else { idioma }, nombres)?,
            base: 0.0,
            nombres: nombres.to_vec(),
            frases: Frases::default(),
            parcial: String::new(),
            auto: auto.then(Turno::default),
            quien,
            personas,
            cinta: Cinta::default(),
        })
    }

    /// Cambia de quién es la voz, a partir de la siguiente frase.
    pub fn cambiar_quien(&mut self, quien: Quien) {
        self.quien = quien;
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
            t.cinta.audio.extend_from_slice(audio);
            t.sin_revisar += audio.len();
        }
        self.cinta.audio.extend_from_slice(audio);
        self.cinta.recortar(self.cinta.fin().saturating_sub(MEMORIA));
        let eventos = self.sesion.push(audio);
        let mut frases = self.frases(eventos);
        frases.extend(self.revisar_idioma()?);
        frases.iter().map(|f| self.firmar(f)).collect()
    }

    pub fn terminar(mut self) -> Res<Vec<String>> {
        let eventos = self.sesion.finish();
        let mut frases = self.frases(eventos);
        frases.extend(self.frases.cerrar());
        frases.iter().map(|f| self.firmar(f)).collect()
    }

    /// La línea con el nombre de quien habló.
    fn firmar(&self, frase: &Frase) -> Res<String> {
        if self.quien == Quien::Yo {
            return Ok(frase.linea(self.quien.nombre()));
        }
        let voz = self.cinta.tramo(a_muestras(frase.inicio), a_muestras(frase.fin));
        let persona = self.personas.borrow_mut().reconocer(&self.modelos.huellas, voz)?;
        Ok(frase.linea(&persona.map_or(self.quien.nombre().into(), |n| format!("Persona {n}"))))
    }

    /// Si la frase en curso está en otro idioma, la repite desde el principio en una sesión nueva.
    fn revisar_idioma(&mut self) -> Res<Vec<Frase>> {
        let Some(t) = &mut self.auto else { return Ok(Vec::new()) };
        if t.resuelto || t.sin_revisar < REVISAR_IDIOMA {
            return Ok(Vec::new());
        }
        t.sin_revisar = 0;
        let voz = self.modelos.idioma.speech(&t.cinta.audio).unwrap_or_default();
        if voz.is_empty() {
            // Puro silencio: basta con guardar el último segundo, por si ahí arranca la voz.
            t.cinta.recortar(t.cinta.fin().saturating_sub(SEGUNDO));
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
        let (audio, desde) = (t.cinta.audio.clone(), t.cinta.desde);
        self.sesion = abrir_sesion(self.modelos, idioma, &self.nombres)?;
        self.base = a_segundos(desde);
        self.parcial.clear();
        let mut frases: Vec<Frase> = self.frases.cerrar().into_iter().collect();
        let eventos = self.sesion.push(&audio);
        frases.extend(self.frases(eventos));
        Ok(frases)
    }

    fn frases(&mut self, eventos: Vec<Event>) -> Vec<Frase> {
        let mut frases = Vec::new();
        for e in eventos {
            match e {
                Event::Commit(mut palabras) => {
                    for p in &mut palabras {
                        p.start += self.base;
                        p.end += self.base;
                    }
                    frases.extend(self.frases.agregar(&palabras));
                    if let (Some(t), Some(ultima)) = (&mut self.auto, palabras.last()) {
                        t.cinta.recortar(a_muestras(ultima.end));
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
        frases
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn una_linea_por_frase() {
        let p = |t: &str, s: f32| Word { text: t.into(), start: s, end: s, join: false };
        let mut f = Frases::default();
        let listas = f.agregar(&[p("Hola", 3661.0), p("a todos.", 3662.0), p("Sigue", 3663.0)]);
        assert_eq!(listas, [Frase { inicio: 3661.0, fin: 3662.0, texto: "Hola a todos.".into() }]);
        assert_eq!(listas[0].linea("Yo"), "[01:01:01] Yo: Hola a todos.");
        assert_eq!(f.agregar(&[p("esto", 3664.0)]), []);
        assert_eq!(f.cerrar().map(|f| f.linea("Persona 2")).as_deref(), Some("[01:01:03] Persona 2: Sigue esto"));
        assert_eq!(f.cerrar(), None);
    }

    #[test]
    fn la_cinta_solo_da_lo_que_conserva() {
        let mut c = Cinta { audio: vec![0.0, 1.0, 2.0, 3.0], desde: 10 };
        assert_eq!(c.tramo(11, 13), [1.0, 2.0]);
        c.recortar(12);
        assert_eq!(c.tramo(11, 13), [2.0]);
        assert_eq!(c.tramo(13, 99), [3.0]);
        assert_eq!(c.tramo(5, 9), [0.0; 0]);
        assert_eq!(c.tramo(50, 60), [0.0; 0]);
    }

    /// Usa los modelos y las voces que genera `revisar.sh`.
    #[test]
    #[ignore = "necesita los modelos y las voces de revisar.sh"]
    fn sigue_el_cambio_de_idioma_y_de_persona() {
        let mut wav = hound::WavReader::open("dist/voces/bilingue.wav").unwrap();
        let audio: Vec<f32> = wav.samples::<i16>().map(|m| f32::from(m.unwrap()) / 32768.0).collect();
        let modelos = cargar_modelos(Path::new("../tinyasr/models"), Path::new("modelos/voxceleb_CAM++.onnx")).unwrap();
        let mut t = Transcriptor::nuevo(&modelos, "auto", Quien::Reunion, Rc::default(), &[]).unwrap();
        let mut lineas = Vec::new();
        for bloque in audio.chunks(1600) {
            lineas.extend(t.escuchar(bloque).unwrap());
        }
        lineas.extend(t.terminar().unwrap());
        let texto = lineas.join("\n");
        println!("{texto}");
        for frase in [
            "Persona 1: Buenos días a todos",
            "Persona 2: I would like to talk about the budget for next quarter",
            "la entrega queda para el viernes",
            "send the report",
        ] {
            assert!(texto.contains(frase), "falta: {frase}");
        }
    }
}
