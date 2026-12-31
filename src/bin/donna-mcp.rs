//! Servidor MCP de Donna por stdin y stdout. Lo abre el agente (Claude, Codex...), no tú.

use std::io::{BufRead, Write};

use donna::Res;
use donna::ajustes::Ajustes;
use donna::juntas::Juntas;
use donna::mcp::Servidor;

fn main() -> Res<()> {
    let carpeta = std::env::args_os().nth(1).map_or_else(|| Ajustes::cargar().transcripciones(), Into::into);
    let servidor = Servidor { juntas: Juntas { carpeta } };
    let mut salida = std::io::stdout().lock();
    for linea in std::io::stdin().lock().lines() {
        if let Some(respuesta) = servidor.atender(&linea?) {
            writeln!(salida, "{respuesta}")?;
            salida.flush()?;
        }
    }
    Ok(())
}
