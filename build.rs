//! Pone el icono de Donna dentro de los .exe, para que Windows lo muestre en el Explorador.

use std::{env, error::Error, path::Path, process::Command};

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=icono");
    // Las pruebas corren en Linux, donde un .exe no existe.
    if env::var("CARGO_CFG_WINDOWS").is_err() {
        return Ok(());
    }
    let objeto = Path::new(&env::var("OUT_DIR")?).join("icono.o");
    // Viene con mingw, que ya se usa para compilar.
    let estado = Command::new("x86_64-w64-mingw32-windres").arg("icono/donna.rc").arg(&objeto).status()?;
    if !estado.success() {
        return Err("windres no pudo leer icono/donna.rc".into());
    }
    println!("cargo:rustc-link-arg-bins={}", objeto.display());
    Ok(())
}
