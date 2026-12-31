//! Emily: escucha la compu y el micrófono, transcribe y guarda en tiempo real.
//!
//! La lógica (`ritmo`, `huella`, `transcribir`) no depende de Windows, para poder probarla y medirla en Docker.

#[cfg(windows)]
pub mod audio;
mod huella;
#[cfg(windows)]
pub mod motor;
#[cfg(any(windows, test))]
mod ritmo;
pub mod transcribir;
#[cfg(windows)]
mod windows;

pub type Res<T> = Result<T, Box<dyn std::error::Error>>;

/// Lo que espera tinyasr: mono, f32 en [-1, 1], 16 kHz.
pub const HZ: u32 = 16_000;
