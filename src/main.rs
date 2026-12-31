//! Etapa 1: graba el audio de la compu a un WAV para comprobar la captura.
//! Uso: emily [segundos] [archivo.wav]

mod audio;

use audio::{HZ, Res};

fn main() -> Res<()> {
    let mut args = std::env::args().skip(1);
    let segundos: u64 = args.next().map_or(Ok(10), |s| s.parse())?;
    let ruta = args.next().unwrap_or_else(|| "grabaciones/prueba.wav".into());
    if let Some(carpeta) = std::path::Path::new(&ruta).parent() {
        std::fs::create_dir_all(carpeta)?;
    }

    let formato = hound::WavSpec {
        channels: 1,
        sample_rate: HZ,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut wav = hound::WavWriter::create(&ruta, formato)?;
    let total = segundos * HZ as u64;
    let (mut escritas, mut pico, mut guardadas) = (0u64, 0f32, 0u64);

    audio::capturar(|bloque| {
        for &m in bloque {
            wav.write_sample(m)?;
            pico = pico.max(m.abs());
        }
        escritas += bloque.len() as u64;
        // Guarda cada segundo: si algo falla, lo grabado ya está en disco.
        if escritas - guardadas >= HZ as u64 {
            wav.flush()?;
            guardadas = escritas;
        }
        Ok(escritas < total)
    })?;

    wav.finalize()?;
    println!("{ruta}: {:.1} s, pico {pico:.3}", escritas as f64 / HZ as f64);
    if pico == 0.0 {
        println!("Solo hubo silencio: ¿estaba sonando algo?");
    }
    Ok(())
}
