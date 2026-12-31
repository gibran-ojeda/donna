# Emily: plan y notas

Mini app que escucha el audio de las reuniones, lo transcribe y lo va guardando en tiempo real.

## Etapas

1. Captura del audio de la compu en Rust (WASAPI loopback). Código escrito, falta compilarlo y probarlo.
2. Pasar el audio por tinyasr y guardar la transcripción en vivo.
3. Barrita de interfaz, simple como la del Bandicam viejo pero con diseño actual.
4. Más adelante: capturas de pantalla por reglas (tiempo, nombres, apodos, temas, peticiones).

## tinyasr (según su documentación y código, aún sin probar aquí)

- Clonado en `../tinyasr`, commit `c2e03f2`. Rust, sin dependencias, licencia Apache 2.0 (código y modelos).
- Modelo para español: `models/en-es-it-pt.tzf.gz` (32 MB). Error por palabra en español: 5.7 % (FLEURS), 8.9 % (Common Voice 17).
- `Session` transcribe en vivo: recibe mono f32 a 16 kHz; `Commit` es texto final y `Partial` puede cambiar.
- Cada sesión reconoce un solo idioma. Falta ver qué pasa al mezclar español e inglés.
- `set_context_phrases` favorece nombres y apodos.
- No separa quién habla.

## Decisiones

- Windows convierte el audio a mono 16 kHz (`autoconvert`), así no hace falta un resampler propio.
- Cuando nada suena, Windows no entrega muestras: se rellena con silencio para no perder el tiempo real.

## Pendiente de Gibs

- Permiso para instalar Rust.
- ¿También se graba el micrófono, o solo lo que suena en la compu?
