//! Huella de voz: distingue a las personas de la reunión por cómo suenan, sin saber quiénes son.

use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

use realfft::{RealFftPlanner, RealToComplex};
use tract_onnx::prelude::*;

use crate::{HZ, Res};

const SEGUNDO: usize = HZ as usize;
/// Con menos voz, la huella no dice nada.
const VOZ_MINIMA: usize = SEGUNDO * 6 / 10;
/// Con esta voz basta; más solo gasta procesador.
const VOZ_MAXIMA: usize = SEGUNDO * 6;
/// Voz necesaria para dar de alta a una persona nueva.
const VOZ_PARA_ALTA: usize = SEGUNDO * 3 / 2;
/// Parecido mínimo (coseno, de -1 a 1) para decir que es la misma persona.
/// Más alto inventa personas; más bajo junta a las que suenan parecido. Medido en notas/plan.md.
const PARECIDO: f32 = 0.4;
/// A quien se le ha oído menos de esto apenas se le conoce: su huella todavía no es confiable y basta un
/// parecido menor. Si no, un "hola, hola" al empezar contaba como otra persona.
const VOZ_CONOCIDA: usize = SEGUNDO * 5 / 2;
const PARECIDO_AL_CONOCER: f32 = 0.25;

/// Lo que espera CAM++: 80 bandas de frecuencia por cada marco de 25 ms, uno cada 10 ms.
const MARCO: usize = 400;
const PASO: usize = 160;
const FFT: usize = 512;
const BANDAS: usize = 80;
const GRAVE: f32 = 20.0;
const AGUDO: f32 = 8000.0;

/// 512 números de norma 1; el producto punto de dos huellas es su parecido.
type Huella = Vec<f32>;

fn normalizar(mut v: Vec<f32>) -> Huella {
    let norma = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::MIN_POSITIVE);
    for x in &mut v {
        *x /= norma;
    }
    v
}

fn parecido(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Los índices de este archivo son menores que 512: caben exactos en un f32.
#[expect(clippy::cast_precision_loss, reason = "solo recibe índices pequeños")]
fn f(n: usize) -> f32 {
    n as f32
}

/// Convierte audio en bandas de frecuencia igual que Kaldi, con lo que se entrenó el modelo.
struct Bandas {
    fft: Arc<dyn RealToComplex<f32>>,
    ventana: Vec<f32>,
    /// Por banda: primera frecuencia de la FFT que usa y el peso de cada una.
    filtros: Vec<(usize, Vec<f32>)>,
}

impl Bandas {
    fn nuevas() -> Self {
        let mel = |hz: f32| 1127.0 * (hz / 700.0).ln_1p();
        let (base, ancho) = (mel(GRAVE), (mel(AGUDO) - mel(GRAVE)) / f(BANDAS + 1));
        let filtros = (0..BANDAS)
            .map(|b| {
                let izquierda = base + f(b) * ancho;
                // Triángulo: sube hasta el centro de la banda y baja hasta el de la siguiente.
                let peso = |k: usize| {
                    let x = (mel(f(k) * AGUDO / f(FFT / 2)) - izquierda) / ancho;
                    x.min(2.0 - x).max(0.0)
                };
                let desde = (0..FFT / 2).find(|&k| peso(k) > 0.0).unwrap_or(0);
                (desde, (desde..FFT / 2).map(peso).take_while(|&p| p > 0.0).collect())
            })
            .collect();
        Self {
            fft: RealFftPlanner::new().plan_fft_forward(FFT),
            ventana: (0..MARCO).map(|i| 0.54 - 0.46 * (TAU * f(i) / f(MARCO - 1)).cos()).collect(),
            filtros,
        }
    }

    /// Las bandas de cada marco, uno tras otro, con promedio cero por banda.
    fn calcular(&self, voz: &[f32]) -> Res<Vec<f32>> {
        let mut entrada = self.fft.make_input_vec();
        let mut salida = self.fft.make_output_vec();
        let mut bandas = Vec::new();
        for marco in voz.windows(MARCO).step_by(PASO) {
            let media = marco.iter().sum::<f32>() / f(MARCO);
            let mut anterior = marco[0] - media;
            entrada.fill(0.0);
            for ((e, &m), v) in entrada.iter_mut().zip(marco).zip(&self.ventana) {
                let actual = m - media;
                *e = (actual - 0.97 * anterior) * v * 32768.0;
                anterior = actual;
            }
            self.fft.process(&mut entrada, &mut salida)?;
            bandas.extend(self.filtros.iter().map(|(desde, pesos)| {
                let energia: f32 = salida[*desde..].iter().zip(pesos).map(|(c, p)| c.norm_sqr() * p).sum();
                energia.max(f32::EPSILON).ln()
            }));
        }
        let mut medias = [0.0; BANDAS];
        let marcos = f(bandas.len() / BANDAS);
        for marco in bandas.chunks(BANDAS) {
            medias.iter_mut().zip(marco).for_each(|(m, b)| *m += b / marcos);
        }
        for marco in bandas.chunks_mut(BANDAS) {
            marco.iter_mut().zip(&medias).for_each(|(b, m)| *b -= m);
        }
        Ok(bandas)
    }
}

/// El modelo CAM++, que convierte voz en una huella.
pub struct Huellas {
    modelo: Arc<TypedRunnableModel>,
    bandas: Bandas,
}

impl Huellas {
    pub fn cargar(ruta: &Path) -> Res<Self> {
        let mut modelo = tract_onnx::onnx().model_for_path(ruta).map_err(|e| format!("{}: {e}", ruta.display()))?;
        let marcos = modelo.symbols.sym("T");
        let forma = tvec!(1.to_dim(), marcos.to_dim(), BANDAS.to_dim());
        modelo.set_input_fact(0, InferenceFact::dt_shape(f32::datum_type(), forma))?;
        Ok(Self { modelo: modelo.into_optimized()?.into_runnable()?, bandas: Bandas::nuevas() })
    }

    /// `None` si hay muy poca voz.
    fn sacar(&self, voz: &[f32]) -> Res<Option<Huella>> {
        if voz.len() < VOZ_MINIMA {
            return Ok(None);
        }
        let sobra = voz.len().saturating_sub(VOZ_MAXIMA);
        let marcos = self.bandas.calcular(&voz[sobra / 2..voz.len() - sobra / 2])?;
        let entrada = tract_ndarray::Array3::from_shape_vec((1, marcos.len() / BANDAS, BANDAS), marcos)?;
        let salida = self.modelo.run(tvec!(entrada.into_tensor().into()))?;
        let huella = salida.first().ok_or("el modelo de huella de voz no respondió")?;
        Ok(Some(normalizar(huella.to_plain_array_view::<f32>()?.iter().copied().collect())))
    }
}

/// Las personas que han hablado, en orden de aparición.
#[derive(Default)]
pub struct Personas {
    /// Suma de las huellas de cada una y cuánta voz se le ha oído.
    conocidas: Vec<(Vec<f32>, usize)>,
}

impl Personas {
    /// Número de la persona que habla (desde 1), o `None` si no alcanza para saberlo.
    pub fn reconocer(&mut self, huellas: &Huellas, voz: &[f32]) -> Res<Option<usize>> {
        Ok(huellas.sacar(voz)?.and_then(|h| self.asignar(&h, voz.len())))
    }

    fn asignar(&mut self, huella: &[f32], voz: usize) -> Option<usize> {
        let parecidos = self.conocidas.iter().map(|(s, _)| parecido(&normalizar(s.clone()), huella));
        let mejor = parecidos.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
        match mejor {
            Some((n, p)) if p >= if self.conocidas[n].1 < VOZ_CONOCIDA { PARECIDO_AL_CONOCER } else { PARECIDO } => {
                let (suma, oida) = &mut self.conocidas[n];
                suma.iter_mut().zip(huella).for_each(|(s, h)| *s += h);
                *oida += voz;
                Some(n + 1)
            }
            _ if voz >= VOZ_PARA_ALTA => {
                self.conocidas.push((huella.to_vec(), voz));
                Some(self.conocidas.len())
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distingue_y_recuerda() {
        let mut p = Personas::default();
        let (ana, beto) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        assert_eq!(p.asignar(&ana, SEGUNDO), None, "muy poca voz para dar de alta a alguien");
        assert_eq!(p.asignar(&ana, VOZ_PARA_ALTA), Some(1));
        assert_eq!(p.asignar(&beto, VOZ_PARA_ALTA), Some(2));
        assert_eq!(p.asignar(&[0.8, 0.0, 0.6], SEGUNDO), Some(1), "una frase corta sí puede ser de alguien conocido");
        assert_eq!(p.asignar(&beto, SEGUNDO), Some(2));
    }

    #[test]
    fn un_saludo_corto_no_es_otra_persona() {
        let mut p = Personas::default();
        let (saludo, despues) = ([1.0, 0.0], [0.3, 0.953_939_2]);
        assert_eq!(p.asignar(&saludo, VOZ_PARA_ALTA), Some(1));
        assert_eq!(p.asignar(&despues, VOZ_CONOCIDA), Some(1), "apenas se le conocía");
        let mut p = Personas::default();
        assert_eq!(p.asignar(&saludo, VOZ_CONOCIDA), Some(1));
        assert_eq!(p.asignar(&despues, VOZ_CONOCIDA), Some(2), "ya se le conocía y no se parece");
    }

    #[test]
    fn un_tono_cae_en_su_banda() {
        // 1000 Hz son 1000 mel: (1000 - 31.7) / 34.7 deja el tono junto al centro de la banda 27.
        let bandas = Bandas::nuevas();
        let mut voz: Vec<f32> = (0..SEGUNDO).map(|i| (TAU * f(i % 16) / 16.0).sin() * 0.1).collect();
        voz[SEGUNDO / 2..].fill(0.0);
        let marcos = bandas.calcular(&voz).unwrap();
        assert_eq!(marcos.len(), 98 * BANDAS);
        let fuerte = (0..BANDAS).max_by(|&a, &b| marcos[a].total_cmp(&marcos[b])).unwrap();
        assert!((26..=28).contains(&fuerte), "banda {fuerte}");
    }
}
