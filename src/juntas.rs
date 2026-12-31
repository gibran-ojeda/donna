//! Lee las transcripciones guardadas, también la que se está escribiendo.

use std::fmt::Write;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use crate::Res;

/// Frases por lectura, para no llenar de golpe la memoria del agente.
const POR_LECTURA: usize = 300;
const RESULTADOS: usize = 50;
const ESPERA_MAXIMA: u64 = 30;

/// La carpeta de transcripciones. Cada junta es un archivo y su nombre empieza con la fecha.
pub struct Juntas {
    pub carpeta: PathBuf,
}

struct Junta {
    frases: Vec<String>,
    /// Segundos desde que se guardó la última frase.
    antiguedad: u64,
}

/// Minúsculas y sin acentos, para que "reunion" encuentre "Reunión".
fn simple(texto: &str) -> String {
    let sin_acento = |c| match c {
        'á' => 'a',
        'é' => 'e',
        'í' => 'i',
        'ó' => 'o',
        'ú' | 'ü' => 'u',
        _ => c,
    };
    texto.to_lowercase().chars().map(sin_acento).collect()
}

impl Juntas {
    /// Los nombres, de la más nueva a la más vieja.
    fn nombres(&self) -> Res<Vec<String>> {
        if !self.carpeta.exists() {
            return Ok(Vec::new()); // todavía no se ha grabado nada
        }
        let mut nombres = Vec::new();
        for archivo in std::fs::read_dir(&self.carpeta)? {
            let nombre = archivo?.file_name().to_string_lossy().into_owned();
            nombres.extend(nombre.strip_suffix(".txt").map(String::from));
        }
        nombres.sort_unstable_by(|a, b| b.cmp(a));
        Ok(nombres)
    }

    fn nueva(&self) -> Res<Option<String>> {
        Ok(self.nombres()?.into_iter().next())
    }

    fn abrir(&self, nombre: &str) -> Res<Junta> {
        // Solo se abre lo que está en la lista: un nombre con `..` no puede salir de la carpeta.
        if !self.nombres()?.iter().any(|n| n == nombre) {
            return Err(format!("no existe la junta {nombre}").into());
        }
        let mut archivo = File::open(self.carpeta.join(format!("{nombre}.txt")))?;
        let mut datos = Vec::new();
        archivo.read_to_end(&mut datos)?;
        let texto = String::from_utf8_lossy(&datos);
        // Lo que sigue al último salto de línea es una frase a medio guardar.
        let completas = texto.rfind('\n').map_or("", |fin| &texto[..fin]);
        Ok(Junta {
            frases: completas.lines().map(String::from).collect(),
            antiguedad: archivo.metadata()?.modified()?.elapsed().unwrap_or_default().as_secs(),
        })
    }

    pub fn listar(&self) -> Res<String> {
        let nombres = self.nombres()?;
        if nombres.is_empty() {
            return Ok("Todavía no hay juntas.".into());
        }
        let mut salida = String::new();
        for nombre in nombres.iter().take(RESULTADOS) {
            let j = self.abrir(nombre)?;
            writeln!(salida, "{nombre}: {} frases, la última hace {} s", j.frases.len(), j.antiguedad)?;
        }
        Ok(salida)
    }

    /// Lee a partir de `desde` (`junta:frases ya leídas`), o la junta más nueva desde el principio.
    /// Si no hay nada nuevo, espera hasta `espera` segundos a que llegue una frase o empiece otra junta.
    pub fn leer(&self, desde: Option<&str>, espera: u64) -> Res<String> {
        let Some(mut nueva) = self.nueva()? else {
            return Ok("Todavía no hay juntas.".into());
        };
        let inicial = nueva.clone();
        let (nombre, leidas) = match desde {
            None => (inicial.as_str(), 0),
            Some(d) => {
                let (nombre, n) = d.rsplit_once(':').ok_or("`desde` debe ser el que dio la lectura anterior")?;
                (nombre, n.parse()?)
            }
        };
        let mut junta = self.abrir(nombre)?;
        for _ in 0..espera.min(ESPERA_MAXIMA) {
            if junta.frases.len() > leidas || nueva != inicial {
                break;
            }
            sleep(Duration::from_secs(1));
            junta = self.abrir(nombre)?;
            nueva = self.nueva()?.unwrap_or(nueva);
        }
        let total = junta.frases.len();
        let hasta = total.min(leidas.saturating_add(POR_LECTURA));
        let nuevas = junta.frases.get(leidas..hasta).unwrap_or_default();

        let mut salida = format!("Junta {nombre}, última frase hace {} s.\n", junta.antiguedad);
        if nuevas.is_empty() {
            salida.push_str("Nada nuevo.\n");
        }
        for frase in nuevas {
            writeln!(salida, "{frase}")?;
        }
        if hasta < total {
            writeln!(salida, "Faltan {} frases por leer.", total - hasta)?;
        }
        if nombre != nueva {
            writeln!(salida, "Hay una junta más nueva: {nueva}. Para leerla, llama sin `desde`.")?;
        }
        write!(salida, "Para seguir: desde = \"{nombre}:{}\"", leidas.max(hasta))?;
        Ok(salida)
    }

    /// Las frases que contienen `texto`, de la junta más nueva a la más vieja.
    pub fn buscar(&self, texto: &str) -> Res<String> {
        let buscado = simple(texto.trim());
        if buscado.is_empty() {
            return Err("falta qué buscar".into());
        }
        let mut salida = String::new();
        let mut encontradas = 0;
        for nombre in self.nombres()? {
            for frase in self.abrir(&nombre)?.frases.iter().filter(|f| simple(f).contains(&buscado)) {
                if encontradas == RESULTADOS {
                    writeln!(salida, "Hay más de {RESULTADOS}; busca algo más específico.")?;
                    return Ok(salida);
                }
                encontradas += 1;
                writeln!(salida, "{nombre} {frase}")?;
            }
        }
        Ok(if salida.is_empty() { "Sin resultados.".into() } else { salida })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Una carpeta temporal con dos juntas inventadas.
    pub(crate) fn de_prueba(nombre: &str) -> Juntas {
        let carpeta = std::env::temp_dir().join(format!("emily-{nombre}-{}", std::process::id()));
        std::fs::create_dir_all(&carpeta).unwrap();
        let guardar = |archivo: &str, texto: &str| std::fs::write(carpeta.join(archivo), texto).unwrap();
        guardar("2026-01-01_10-00-00.txt", "[00:00:01] Persona 1: La reunión es el lunes.\n");
        guardar("2026-01-02_10-00-00.txt", "[00:00:01] Yo: Hola.\n[00:00:03] Persona 1: Revisión del plan.\n[00:0");
        guardar("notas.md", "esto no es una junta");
        Juntas { carpeta }
    }

    #[test]
    fn lee_solo_lo_nuevo_y_completo() {
        let j = de_prueba("leer");
        let todo = j.leer(None, 0).unwrap();
        assert!(todo.contains("Yo: Hola.\n[00:00:03] Persona 1: Revisión del plan.\nPara seguir"), "{todo}");
        assert!(todo.ends_with("desde = \"2026-01-02_10-00-00:2\""), "{todo}");
        let resto = j.leer(Some("2026-01-02_10-00-00:1"), 0).unwrap();
        assert!(!resto.contains("Hola") && resto.contains("Revisión"), "{resto}");
        let nada = j.leer(Some("2026-01-02_10-00-00:2"), 0).unwrap();
        assert!(nada.contains("Nada nuevo.") && nada.ends_with(":2\""), "{nada}");
        assert!(
            j.leer(Some("2026-01-01_10-00-00:0"), 0).unwrap().contains("Hay una junta más nueva: 2026-01-02_10-00-00")
        );
    }

    #[test]
    fn espera_la_siguiente_frase() {
        let j = de_prueba("espera");
        let ruta = j.carpeta.join("2026-01-02_10-00-00.txt");
        let escritor = std::thread::spawn(move || {
            sleep(Duration::from_millis(300));
            std::fs::write(ruta, "a\nb\nllegó\n").unwrap();
        });
        assert!(j.leer(Some("2026-01-02_10-00-00:2"), 10).unwrap().contains("llegó"));
        escritor.join().unwrap();

        let ruta = j.carpeta.join("2026-01-03_10-00-00.txt");
        let escritor = std::thread::spawn(move || {
            sleep(Duration::from_millis(300));
            std::fs::write(ruta, "").unwrap();
        });
        assert!(j.leer(Some("2026-01-02_10-00-00:3"), 10).unwrap().contains("Hay una junta más nueva: 2026-01-03"));
        escritor.join().unwrap();
    }

    #[test]
    fn reparte_las_lecturas_largas() {
        let j = de_prueba("larga");
        std::fs::write(j.carpeta.join("2026-01-03_10-00-00.txt"), "frase\n".repeat(POR_LECTURA + 5)).unwrap();
        let primera = j.leer(None, 0).unwrap();
        assert!(primera.contains("Faltan 5 frases") && primera.ends_with(":300\""));
        assert_eq!(j.leer(Some("2026-01-03_10-00-00:300"), 0).unwrap().matches("frase\n").count(), 5);
    }

    #[test]
    fn no_sale_de_la_carpeta() {
        let j = de_prueba("fuera");
        for desde in ["../secreto:0", "notas.md:0", "sin numero", "2026-01-02_10-00-00:x"] {
            assert!(j.leer(Some(desde), 0).is_err(), "{desde}");
        }
    }

    #[test]
    fn busca_sin_acentos_ni_mayusculas() {
        let j = de_prueba("buscar");
        assert_eq!(j.buscar("REUNION").unwrap(), "2026-01-01_10-00-00 [00:00:01] Persona 1: La reunión es el lunes.\n");
        assert_eq!(j.buscar("presupuesto").unwrap(), "Sin resultados.");
        assert!(j.buscar(" ").is_err());
        assert!(j.listar().unwrap().starts_with("2026-01-02_10-00-00: 2 frases"));
        let vacia = Juntas { carpeta: j.carpeta.join("no-existe") };
        assert_eq!(vacia.leer(None, 0).unwrap(), "Todavía no hay juntas.");
        assert_eq!(vacia.listar().unwrap(), "Todavía no hay juntas.");
    }
}
