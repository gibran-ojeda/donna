//! Donna: escucha la compu y el micrófono, transcribe y guarda en tiempo real.
//!
//! La lógica (`ritmo`, `huella`, `transcribir`, `juntas`, `ajustes`, `mcp`) no depende de Windows,
//! para poder probarla y medirla en Docker.

pub mod ajustes;
#[cfg(windows)]
pub mod audio;
mod huella;
pub mod juntas;
pub mod mcp;
#[cfg(windows)]
pub mod motor;
#[cfg(any(windows, test))]
mod ritmo;
pub mod transcribir;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::copiar;

use std::path::PathBuf;

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Lo que espera tinyasr: mono, f32 en [-1, 1], 16 kHz.
pub const HZ: u32 = 16_000;

/// La carpeta de Donna: la que contiene a `dist/`, donde queda el .exe.
#[must_use]
pub fn carpeta() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.to_path_buf()))
        .unwrap_or_else(|| ".".into())
}
