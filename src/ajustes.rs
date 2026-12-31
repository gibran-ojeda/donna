//! Lo que se elige una vez y Donna recuerda. También lo lee el MCP, para encontrar las juntas.
//!
//! Vive en `.donna`, en la carpeta del usuario, y no en `AppData`: Windows le muestra a algunas apps su propia copia
//! de `AppData`, y el MCP que abren esas apps no vería los cambios.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::Res;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ajustes {
    /// Dónde se guardan las transcripciones; `None` si todavía no se elige.
    pub carpeta: Option<PathBuf>,
    /// El micrófono se escucha siempre, no solo durante una reunión.
    pub microfono_abierto: bool,
}

fn usuario() -> PathBuf {
    std::env::home_dir().unwrap_or_else(|| ".".into())
}

fn archivo() -> PathBuf {
    usuario().join(".donna").join("ajustes.json")
}

impl Ajustes {
    #[must_use]
    pub fn cargar() -> Self {
        Self::leer(&archivo())
    }

    pub fn guardar(&self) -> Res<()> {
        self.escribir(&archivo())
    }

    /// La carpeta elegida o, si no hay, la que se sugiere.
    #[must_use]
    pub fn transcripciones(&self) -> PathBuf {
        self.carpeta.clone().unwrap_or_else(|| {
            let anterior = crate::carpeta().join("transcripciones"); // la de siempre, para no perder lo ya guardado
            if anterior.is_dir() { anterior } else { usuario().join("Donna") }
        })
    }

    /// Si el archivo no existe o está dañado, vuelve a los valores iniciales: solo se pierde una elección.
    fn leer(ruta: &Path) -> Self {
        let datos: Value = std::fs::read(ruta).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
        Self {
            carpeta: datos["carpeta"].as_str().map(PathBuf::from),
            microfono_abierto: datos["microfono_abierto"].as_bool().unwrap_or(false),
        }
    }

    fn escribir(&self, ruta: &Path) -> Res<()> {
        if let Some(carpeta) = ruta.parent() {
            std::fs::create_dir_all(carpeta)?;
        }
        let datos = json!({ "carpeta": self.carpeta, "microfono_abierto": self.microfono_abierto });
        Ok(std::fs::write(ruta, format!("{datos:#}\n"))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recuerda_lo_elegido() {
        let ruta = std::env::temp_dir().join(format!("donna-ajustes-{}/a.json", std::process::id()));
        assert_eq!(Ajustes::leer(&ruta), Ajustes::default());
        let elegidos = Ajustes { carpeta: Some("/juntas/año".into()), microfono_abierto: true };
        elegidos.escribir(&ruta).unwrap();
        assert_eq!(Ajustes::leer(&ruta), elegidos);
        assert_eq!(elegidos.transcripciones(), Path::new("/juntas/año"));
        std::fs::write(&ruta, "{ dañado").unwrap();
        assert_eq!(Ajustes::leer(&ruta), Ajustes::default());
    }

    #[test]
    fn sugiere_una_carpeta_del_usuario() {
        assert!(Ajustes::default().transcripciones().ends_with("Donna"));
    }
}
