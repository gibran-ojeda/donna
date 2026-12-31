//! La carpeta de transcripciones: quién escribe, qué junta está en curso y de qué proyecto es cada una.
//!
//! ```text
//! carpeta/
//!   2026-01-02_10-00-00.txt        una junta sin proyecto, o la que se está escribiendo
//!   2026-01-02_10-00-00.proyecto   a qué proyecto se irá al terminar
//!   Fulano/2026-01-01_09-00-00.txt una junta de Fulano
//!   .en-curso.json                 el registro de Donna: qué escribe ahora y dónde
//!   .en-curso.lock                 bloqueado mientras Donna transcribe
//! ```
//!
//! La junta en curso no cambia de lugar: Donna la acomoda en su proyecto al terminar.

use std::fmt::Write;
use std::fs::{File, TryLockError};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};

use crate::Res;

/// Frases por lectura, para no llenar de golpe la memoria del agente.
const POR_LECTURA: usize = 300;
const RESULTADOS: usize = 50;
const ESPERA_MAXIMA: u64 = 30;

const REGISTRO: &str = ".en-curso.json";
const CANDADO: &str = ".en-curso.lock";
const ETIQUETA: &str = "proyecto";
const LARGO_PROYECTO: usize = 60;

pub struct Juntas {
    pub carpeta: PathBuf,
}

/// Dónde está una junta y de quién es.
struct Ficha {
    nombre: String,
    proyecto: Option<String>,
    ruta: PathBuf,
}

struct Contenido {
    frases: Vec<String>,
    /// Segundos desde que se guardó la última frase.
    antiguedad: u64,
}

/// Mientras vive, Donna está transcribiendo esta junta.
pub struct EnCurso {
    juntas: Juntas,
    nombre: String,
    ruta: PathBuf,
    candado: File,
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
    texto.trim().to_lowercase().chars().map(sin_acento).collect()
}

/// Los nombres que pone Donna: `2026-12-31_02-45-10`. Lo demás que haya en la carpeta no se toca ni se lee.
fn es_junta(nombre: &str) -> bool {
    let molde = "0000-00-00_00-00-00";
    nombre.len() == molde.len()
        && nombre.chars().zip(molde.chars()).all(|(c, m)| if m == '0' { c.is_ascii_digit() } else { c == m })
}

/// El nombre del proyecto será el de una carpeta: no puede salir de la principal ni ser inválido en Windows.
fn validar_proyecto(nombre: &str) -> Res<&str> {
    let nombre = nombre.trim();
    let base = nombre.split('.').next().unwrap_or_default().trim().to_uppercase();
    let reservado = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (base.chars().count() == 4 && (base.starts_with("COM") || base.starts_with("LPT")));
    let invalido = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    if nombre.is_empty()
        || nombre.chars().count() > LARGO_PROYECTO
        || nombre.starts_with('.')
        || nombre.ends_with('.')
        || nombre.contains(invalido)
        || reservado
    {
        return Err("ese nombre de proyecto no sirve como carpeta; usa letras, números y espacios".into());
    }
    Ok(nombre)
}

fn mismo_proyecto(a: Option<&str>, b: Option<&str>) -> bool {
    a.map(simple) == b.map(simple)
}

fn abrir(ficha: &Ficha) -> Res<Contenido> {
    let mut archivo = File::open(&ficha.ruta)?;
    let mut datos = Vec::new();
    archivo.read_to_end(&mut datos)?;
    let texto = String::from_utf8_lossy(&datos);
    // Lo que sigue al último salto de línea es una frase a medio guardar.
    let completas = texto.rfind('\n').map_or("", |fin| &texto[..fin]);
    Ok(Contenido {
        frases: completas.lines().map(String::from).collect(),
        antiguedad: archivo.metadata()?.modified()?.elapsed().unwrap_or_default().as_secs(),
    })
}

/// Lo que escribe Donna.
impl Juntas {
    /// Registra la junta que Donna va a escribir en `ruta`. Falla si otra Donna ya usa la carpeta.
    pub fn empezar(ruta: &Path) -> Res<EnCurso> {
        let carpeta = ruta.parent().ok_or("falta la carpeta de la transcripción")?.to_path_buf();
        let nombre = ruta.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        std::fs::create_dir_all(&carpeta)?;
        let candado = File::create(carpeta.join(CANDADO))?;
        // El MCP lo toma por un instante para saber si está libre: se insiste un poco.
        let ocupado = (0..10).all(|_| {
            let ocupado = matches!(candado.try_lock(), Err(TryLockError::WouldBlock));
            if ocupado {
                sleep(Duration::from_millis(30));
            }
            ocupado
        });
        if ocupado {
            return Err("Donna ya está transcribiendo en esa carpeta".into());
        }
        let juntas = Self { carpeta };
        juntas.acomodar();
        let registro = json!({ "junta": nombre, "ruta": ruta });
        std::fs::write(juntas.carpeta.join(REGISTRO), format!("{registro:#}\n"))?;
        Ok(EnCurso { juntas, nombre, ruta: ruta.into(), candado })
    }

    /// Lleva a su proyecto las juntas terminadas que ya tienen uno.
    fn acomodar(&self) {
        for ficha in self.fichas().unwrap_or_default() {
            if let Some(proyecto) = ficha.proyecto.as_deref().filter(|_| ficha.ruta.parent() == Some(&self.carpeta)) {
                // Si no se puede mover, se queda donde está con su etiqueta: no se pierde ni se confunde.
                let _ = self.mover(&ficha, proyecto);
            }
        }
    }
}

impl EnCurso {
    /// Cierra el registro y acomoda la junta en su proyecto. Devuelve dónde quedó.
    pub fn terminar(self) -> Res<PathBuf> {
        let _ = std::fs::remove_file(self.juntas.carpeta.join(REGISTRO));
        drop(self.candado);
        let _ = std::fs::remove_file(self.juntas.carpeta.join(CANDADO));
        self.juntas.acomodar();
        let fichas = self.juntas.fichas()?;
        let ruta = fichas.into_iter().find(|f| f.nombre == self.nombre).map(|f| f.ruta);
        Ok(ruta.unwrap_or(self.ruta))
    }
}

/// Lo que consulta el MCP. `proyecto` limita todo a ese proyecto; `None`, a las juntas sin proyecto.
impl Juntas {
    /// Todas, de la más nueva a la más vieja.
    fn fichas(&self) -> Res<Vec<Ficha>> {
        if !self.carpeta.exists() {
            return Ok(Vec::new()); // todavía no se ha grabado nada
        }
        let mut fichas = Vec::new();
        self.agregar(&mut fichas, &self.carpeta, None)?;
        for hijo in std::fs::read_dir(&self.carpeta)? {
            let hijo = hijo?;
            let nombre = hijo.file_name().to_string_lossy().into_owned();
            if hijo.file_type()?.is_dir() && !nombre.starts_with('.') {
                // Una carpeta ajena sin permiso de lectura no debe impedir ver las juntas.
                let _ = self.agregar(&mut fichas, &hijo.path(), Some(&nombre));
            }
        }
        fichas.sort_unstable_by(|a, b| b.nombre.cmp(&a.nombre));
        Ok(fichas)
    }

    fn agregar(&self, fichas: &mut Vec<Ficha>, carpeta: &Path, proyecto: Option<&str>) -> Res<()> {
        for archivo in std::fs::read_dir(carpeta)? {
            let ruta = archivo?.path();
            let nombre = ruta.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            if es_junta(&nombre) && ruta.extension().is_some_and(|e| e == "txt") {
                let proyecto = proyecto.map(String::from).or_else(|| self.etiqueta(&nombre));
                fichas.push(Ficha { nombre, proyecto, ruta });
            }
        }
        Ok(())
    }

    fn ruta_etiqueta(&self, junta: &str) -> PathBuf {
        self.carpeta.join(junta).with_extension(ETIQUETA)
    }

    fn etiqueta(&self, junta: &str) -> Option<String> {
        let texto = std::fs::read_to_string(self.ruta_etiqueta(junta)).ok()?;
        validar_proyecto(&texto).ok().map(String::from)
    }

    /// La junta que Donna está escribiendo.
    fn en_curso(&self) -> Option<String> {
        let candado = File::open(self.carpeta.join(CANDADO)).ok()?;
        if !matches!(candado.try_lock_shared(), Err(TryLockError::WouldBlock)) {
            return None; // nadie lo tiene: Donna no está transcribiendo, o se cerró de golpe
        }
        let registro: Value = serde_json::from_slice(&std::fs::read(self.carpeta.join(REGISTRO)).ok()?).ok()?;
        registro["junta"].as_str().map(String::from)
    }

    fn mover(&self, ficha: &Ficha, proyecto: &str) -> Res<()> {
        let carpeta = self.carpeta.join(proyecto);
        let destino = carpeta.join(format!("{}.txt", ficha.nombre));
        if destino.exists() {
            return Err("ese proyecto ya tiene una junta con ese nombre".into());
        }
        std::fs::create_dir_all(carpeta)?;
        std::fs::rename(&ficha.ruta, destino)?;
        match std::fs::remove_file(self.ruta_etiqueta(&ficha.nombre)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Liga la junta a un proyecto y devuelve el nombre que quedó: si ya existe uno igual salvo acentos o
    /// mayúsculas, se usa ese.
    fn ligar(&self, ficha: &Ficha, proyecto: &str) -> Res<String> {
        let pedido = validar_proyecto(proyecto)?;
        let existente = self.fichas()?.into_iter().filter_map(|f| f.proyecto).find(|p| simple(p) == simple(pedido));
        let proyecto = existente.unwrap_or_else(|| pedido.into());
        if self.en_curso().as_ref() == Some(&ficha.nombre) {
            std::fs::write(self.ruta_etiqueta(&ficha.nombre), &proyecto)?;
        } else {
            self.mover(ficha, &proyecto)?;
        }
        Ok(proyecto)
    }

    /// Dice qué está transcribiendo Donna y, si no tiene proyecto, lo liga al indicado.
    pub fn conectar(&self, proyecto: Option<&str>) -> Res<String> {
        if let Some(p) = proyecto {
            validar_proyecto(p)?;
        }
        let actual = self.en_curso();
        let Some(ficha) = self.fichas()?.into_iter().find(|f| Some(&f.nombre) == actual.as_ref()) else {
            return Ok(
                "Donna no está transcribiendo. Pide al usuario que presione el botón rojo, o usa `listar` para \
                       ver las juntas anteriores."
                    .into(),
            );
        };
        let estado = match (&ficha.proyecto, proyecto) {
            (Some(de), _) if !mismo_proyecto(Some(de), proyecto) => {
                return Ok(format!(
                    "Donna está transcribiendo una junta de otro proyecto: {de}. No la leas. Avisa al usuario y \
                     pregúntale qué hacer. Si te confirma que es de este proyecto, usa `asignar` con `cambiar`: true \
                     y la junta {}.",
                    ficha.nombre
                ));
            }
            (Some(de), _) => format!("Proyecto: {de}"),
            (None, Some(p)) => format!("Proyecto: {} (la acabo de ligar)", self.ligar(&ficha, p)?),
            (None, None) => "Sin proyecto. Si trabajas en uno, vuelve a llamar a `conectar` con su nombre.".into(),
        };
        Ok(format!(
            "Donna está transcribiendo.\nJunta: {}\n{estado}\nRuta: {}\nPara leerla: `leer` con el mismo proyecto.",
            ficha.nombre,
            ficha.ruta.display()
        ))
    }

    /// Cambia de proyecto una junta. Si ya es de otro, hace falta `cambiar`.
    pub fn asignar(&self, junta: &str, proyecto: &str, cambiar: bool) -> Res<String> {
        let ficha = self.fichas()?.into_iter().find(|f| f.nombre == junta).ok_or("no existe esa junta")?;
        if mismo_proyecto(ficha.proyecto.as_deref(), Some(proyecto)) {
            return Ok("Ya era de ese proyecto.".into());
        }
        if ficha.proyecto.is_some() && !cambiar {
            return Err("esa junta ya es de otro proyecto; pregunta al usuario antes de cambiarla".into());
        }
        Ok(format!("La junta {junta} ahora es de {}.", self.ligar(&ficha, proyecto)?))
    }

    fn del_proyecto(&self, proyecto: Option<&str>) -> Res<Vec<Ficha>> {
        let mut fichas = self.fichas()?;
        fichas.retain(|f| mismo_proyecto(f.proyecto.as_deref(), proyecto));
        Ok(fichas)
    }

    /// Una junta del proyecto, con su contenido. Si justo se está acomodando, la vuelve a buscar.
    fn buscar_junta(&self, proyecto: Option<&str>, junta: &str) -> Res<Contenido> {
        let encontrar = || -> Res<Contenido> {
            let fichas = self.del_proyecto(proyecto)?;
            abrir(fichas.iter().find(|f| f.nombre == junta).ok_or("esa junta no existe o es de otro proyecto")?)
        };
        encontrar().or_else(|_| {
            sleep(Duration::from_millis(100));
            encontrar()
        })
    }

    pub fn listar(&self, proyecto: Option<&str>) -> Res<String> {
        let actual = self.en_curso();
        let mut salida = String::new();
        let mut escribir = |titulo: &str, fichas: Vec<Ficha>| -> Res<()> {
            writeln!(salida, "{titulo}: {}", fichas.len())?;
            for f in fichas.iter().take(RESULTADOS) {
                let en_curso = if actual.as_ref() == Some(&f.nombre) { ", en curso" } else { "" };
                writeln!(salida, "- {}: {} frases{en_curso}", f.nombre, abrir(f)?.frases.len())?;
            }
            Ok(())
        };
        if let Some(p) = proyecto {
            escribir(&format!("Juntas de {p}"), self.del_proyecto(proyecto)?)?;
        }
        escribir("Juntas sin proyecto", self.del_proyecto(None)?)?;
        Ok(salida)
    }

    /// Lee a partir de `desde` (`junta:frases ya leídas`), o la junta más nueva del proyecto desde el principio.
    /// Si no hay nada nuevo, espera hasta `espera` segundos a que llegue una frase o termine la junta.
    pub fn leer(&self, proyecto: Option<&str>, desde: Option<&str>, espera: u64) -> Res<String> {
        let (nombre, leidas) = match desde {
            Some(d) => {
                let (nombre, n) = d.rsplit_once(':').ok_or("`desde` debe ser el que dio la lectura anterior")?;
                (nombre.to_string(), n.parse()?)
            }
            None => match self.del_proyecto(proyecto)?.into_iter().next() {
                Some(f) => (f.nombre, 0),
                None => return Ok("No hay juntas aquí. Usa `conectar` para ligar la que está en curso.".into()),
            },
        };
        let mut junta = self.buscar_junta(proyecto, &nombre)?;
        let mut en_curso = self.en_curso();
        for _ in 0..espera.min(ESPERA_MAXIMA) {
            if junta.frases.len() > leidas || en_curso.as_ref() != Some(&nombre) {
                break;
            }
            sleep(Duration::from_secs(1));
            en_curso = self.en_curso();
            junta = self.buscar_junta(proyecto, &nombre)?;
        }
        let total = junta.frases.len();
        let hasta = total.min(leidas.saturating_add(POR_LECTURA));
        let nuevas = junta.frases.get(leidas..hasta).unwrap_or_default();

        let mut salida = if en_curso.as_ref() == Some(&nombre) {
            format!("Junta {nombre}, en curso, última frase hace {} s.\n", junta.antiguedad)
        } else {
            format!("Junta {nombre}, terminada.\n")
        };
        if nuevas.is_empty() {
            salida.push_str("Nada nuevo.\n");
        }
        for frase in nuevas {
            writeln!(salida, "{frase}")?;
        }
        if hasta < total {
            writeln!(salida, "Faltan {} frases por leer.", total - hasta)?;
        }
        if en_curso.is_some_and(|e| e != nombre) {
            salida.push_str("Donna está transcribiendo otra junta. Para saber de quién es, usa `conectar`.\n");
        }
        write!(salida, "Para seguir: desde = \"{nombre}:{}\"", leidas.max(hasta))?;
        Ok(salida)
    }

    /// Las frases del proyecto que contienen `texto`, de la junta más nueva a la más vieja.
    pub fn buscar(&self, proyecto: Option<&str>, texto: &str) -> Res<String> {
        let buscado = simple(texto);
        if buscado.is_empty() {
            return Err("falta qué buscar".into());
        }
        let mut salida = String::new();
        let mut encontradas = 0;
        for ficha in self.del_proyecto(proyecto)? {
            for frase in abrir(&ficha)?.frases.iter().filter(|f| simple(f).contains(&buscado)) {
                if encontradas == RESULTADOS {
                    writeln!(salida, "Hay más de {RESULTADOS}; busca algo más específico.")?;
                    return Ok(salida);
                }
                encontradas += 1;
                writeln!(salida, "{} {frase}", ficha.nombre)?;
            }
        }
        Ok(if salida.is_empty() { "Sin resultados.".into() } else { salida })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    const VIEJA: &str = "2026-01-01_10-00-00";
    const NUEVA: &str = "2026-01-02_10-00-00";

    /// Una carpeta temporal con una junta de Fulano, una sin proyecto y archivos ajenos.
    pub(crate) fn de_prueba(nombre: &str) -> Juntas {
        let carpeta = std::env::temp_dir().join(format!("donna-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&carpeta);
        std::fs::create_dir_all(carpeta.join("Fulano")).unwrap();
        let guardar = |archivo: &str, texto: &str| std::fs::write(carpeta.join(archivo), texto).unwrap();
        guardar(&format!("Fulano/{VIEJA}.txt"), "[00:00:01] Persona 1: La reunión es el lunes.\n");
        guardar(
            &format!("{NUEVA}.txt"),
            "[00:00:01] Yo: Hola.\n[00:00:03] Persona 1: Revisión del plan de la reunión.\n[00:0",
        );
        guardar("contraseñas.txt", "esto no es una junta\n");
        Juntas { carpeta }
    }

    /// Donna empieza a transcribir una junta nueva.
    fn grabar(j: &Juntas, nombre: &str) -> (EnCurso, PathBuf) {
        let ruta = j.carpeta.join(format!("{nombre}.txt"));
        let en_curso = Juntas::empezar(&ruta).unwrap();
        std::fs::write(&ruta, "[00:00:01] Yo: Empezamos.\n").unwrap();
        (en_curso, ruta)
    }

    #[test]
    fn liga_la_junta_y_la_acomoda_al_terminar() {
        let j = de_prueba("ligar");
        assert!(j.conectar(Some("Pepito")).unwrap().contains("no está transcribiendo"));
        let nombre = "2026-01-03_10-00-00";
        let (en_curso, ruta) = grabar(&j, nombre);
        assert!(j.conectar(None).unwrap().contains("Sin proyecto"));
        let r = j.conectar(Some("Pepito")).unwrap();
        assert!(r.contains("Proyecto: Pepito (la acabo de ligar)") && r.contains(ruta.to_str().unwrap()), "{r}");
        assert!(ruta.exists(), "en curso no se mueve");
        assert!(j.conectar(Some("pepito")).unwrap().contains("Proyecto: Pepito\n"));
        assert!(j.leer(Some("Pepito"), None, 0).unwrap().contains("en curso"));

        // Desde otro proyecto avisa y no deja leer ni cambiarla sin permiso.
        let r = j.conectar(Some("Fulano")).unwrap();
        assert!(r.contains("otro proyecto: Pepito. No la leas") && !r.contains("Ruta"), "{r}");
        assert!(j.leer(Some("Fulano"), Some(&format!("{nombre}:0")), 0).is_err());
        assert!(j.asignar(nombre, "Fulano", false).is_err());

        assert!(Juntas::empezar(&j.carpeta.join("2026-01-04_10-00-00.txt")).is_err(), "solo una Donna a la vez");
        let final_ = en_curso.terminar().unwrap();
        assert_eq!(final_, j.carpeta.join("Pepito").join(format!("{nombre}.txt")));
        assert!(!j.carpeta.join(CANDADO).exists() && !j.carpeta.join(REGISTRO).exists(), "no deja archivos suyos");
        assert!(final_.exists() && !ruta.exists() && !j.ruta_etiqueta(nombre).exists());
        assert!(j.leer(Some("Pepito"), Some(&format!("{nombre}:0")), 30).unwrap().contains("terminada"));
    }

    #[test]
    fn si_donna_se_cierra_de_golpe_se_acomoda_despues() {
        let j = de_prueba("golpe");
        let (en_curso, ruta) = grabar(&j, "2026-01-03_10-00-00");
        j.conectar(Some("Pepito")).unwrap();
        drop(en_curso); // el registro se queda, pero ya nadie tiene el candado
        assert!(j.conectar(Some("Pepito")).unwrap().contains("no está transcribiendo"));
        let (otra, _) = grabar(&j, "2026-01-04_10-00-00");
        assert!(!ruta.exists() && j.leer(Some("Pepito"), None, 0).unwrap().contains("Empezamos"));
        assert!(otra.terminar().unwrap().ends_with("2026-01-04_10-00-00.txt"));
    }

    #[test]
    fn cada_proyecto_ve_solo_lo_suyo() {
        let j = de_prueba("separar");
        let r = j.buscar(Some("fulano"), "REUNION").unwrap();
        assert_eq!(r, format!("{VIEJA} [00:00:01] Persona 1: La reunión es el lunes.\n"));
        assert_eq!(j.buscar(Some("Pepito"), "reunion").unwrap(), "Sin resultados.");
        assert!(j.buscar(None, "reunion").unwrap().starts_with(NUEVA));
        assert!(j.buscar(None, " ").is_err());
        assert_eq!(
            j.listar(Some("Fulano")).unwrap(),
            format!("Juntas de Fulano: 1\n- {VIEJA}: 1 frases\nJuntas sin proyecto: 1\n- {NUEVA}: 2 frases\n")
        );
        assert!(!j.listar(Some("Pepito")).unwrap().contains(VIEJA));
        assert!(j.leer(Some("Pepito"), None, 0).unwrap().contains("No hay juntas"));
    }

    #[test]
    fn asigna_juntas_terminadas() {
        let j = de_prueba("asignar");
        assert_eq!(j.asignar(NUEVA, "FULANO", false).unwrap(), format!("La junta {NUEVA} ahora es de Fulano."));
        assert!(j.asignar(NUEVA, "Fulano", false).unwrap().contains("Ya era"));
        assert!(j.asignar(NUEVA, "Pepito", false).is_err());
        assert!(j.asignar(NUEVA, "Pepito", true).unwrap().contains("Pepito"));
        assert!(j.asignar("contraseñas", "Pepito", true).is_err());
        // Nunca encima de otra.
        std::fs::write(j.carpeta.join(format!("{NUEVA}.txt")), "otra\n").unwrap();
        let repetida = j.fichas().unwrap().into_iter().find(|f| f.proyecto.is_none()).unwrap();
        assert!(j.mover(&repetida, "Pepito").is_err());
    }

    #[test]
    fn rechaza_proyectos_que_no_sirven_como_carpeta() {
        for malo in ["", " ", "..", "../x", "a/b", r"a\b", "C:", ".oculto", "fin.", "nul", "COM1.txt", "a\nb"] {
            assert!(validar_proyecto(malo).is_err(), "{malo:?}");
        }
        assert!(validar_proyecto(&"a".repeat(LARGO_PROYECTO + 1)).is_err());
        for bueno in ["Fulano", "Cliente Ñandú 2", "v1.2", "Común"] {
            assert_eq!(validar_proyecto(bueno).unwrap(), bueno);
        }
        let j = de_prueba("malos");
        assert!(j.asignar(NUEVA, "../fuera", true).is_err());
        // Una etiqueta alterada a mano tampoco saca la junta de la carpeta.
        std::fs::write(j.ruta_etiqueta(NUEVA), "../fuera").unwrap();
        j.acomodar();
        assert!(j.leer(None, None, 0).unwrap().contains(NUEVA));
    }

    #[test]
    fn lee_solo_lo_nuevo_y_completo() {
        let j = de_prueba("leer");
        let todo = j.leer(None, None, 0).unwrap();
        assert!(
            todo.contains("Yo: Hola.\n[00:00:03] Persona 1: Revisión del plan de la reunión.\nPara seguir"),
            "{todo}"
        );
        assert!(todo.ends_with(&format!("desde = \"{NUEVA}:2\"")), "{todo}");
        let resto = j.leer(None, Some(&format!("{NUEVA}:1")), 0).unwrap();
        assert!(!resto.contains("Hola") && resto.contains("Revisión"), "{resto}");
        let nada = j.leer(None, Some(&format!("{NUEVA}:2")), 30).unwrap();
        assert!(nada.contains("terminada") && nada.contains("Nada nuevo.") && nada.ends_with(":2\""), "{nada}");
        for desde in ["../secreto:0", "contraseñas:0", "sin numero", "2026-01-02_10-00-00:x"] {
            assert!(j.leer(None, Some(desde), 0).is_err(), "{desde}");
        }
        let (_en_curso, _) = grabar(&j, "2026-01-03_10-00-00");
        assert!(j.leer(Some("Fulano"), None, 0).unwrap().contains("otra junta"));
    }

    #[test]
    fn espera_la_siguiente_frase() {
        let j = de_prueba("espera");
        let (en_curso, ruta) = grabar(&j, "2026-01-03_10-00-00");
        let escritor = std::thread::spawn(move || {
            sleep(Duration::from_millis(300));
            std::fs::write(ruta, "a\nllegó\n").unwrap();
        });
        assert!(j.leer(None, Some("2026-01-03_10-00-00:1"), 10).unwrap().contains("llegó"));
        escritor.join().unwrap();
        drop(en_curso);
    }

    #[test]
    fn reparte_las_lecturas_largas() {
        let j = de_prueba("larga");
        std::fs::write(j.carpeta.join("2026-01-03_10-00-00.txt"), "frase\n".repeat(POR_LECTURA + 5)).unwrap();
        let primera = j.leer(None, None, 0).unwrap();
        assert!(primera.contains("Faltan 5 frases") && primera.ends_with(":300\""));
        assert_eq!(j.leer(None, Some("2026-01-03_10-00-00:300"), 0).unwrap().matches("frase\n").count(), 5);
        let vacia = Juntas { carpeta: j.carpeta.join("no-existe") };
        assert!(vacia.leer(None, None, 0).unwrap().contains("No hay juntas"));
        assert!(vacia.conectar(None).unwrap().contains("no está transcribiendo"));
    }
}
