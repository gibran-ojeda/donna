# Emily: plan y notas

Mini app que escucha el audio de las reuniones, lo transcribe y lo va guardando en tiempo real.

## Alcance uno (MVP): solo audio

- Audio de la compu (WASAPI loopback) y micrófono, cada uno en su pista: "Reunión" y "Yo".
- El micrófono se capta solo mientras Teams o Chrome (Meet) lo tengan abierto.
- Transcripción en vivo con tinyasr, en CPU. Español e inglés, reconocidos en cada frase.
- Barrita flotante. Cada frase se guarda al momento en `transcripciones/<fecha>.txt`.

Después, fuera de este alcance: capturas de pantalla por reglas (tiempo, nombres, apodos, temas, peticiones) y saber quién habla a partir de la ventana de la reunión.

## Uso

- Compilar, desde WSL: `./compilar.sh`. Revisar las reglas: `./revisar.sh`. Rust y mingw viven en la imagen de Docker `emily-build`.
- Abrir `dist/emily.exe`. Necesita `../tinyasr/models` en su lugar.
- `dist/emily-cli.exe --ayuda` hace lo mismo en la terminal; `emily-cli microfono` dice qué app usa el micrófono.
- `nombres.txt` (opcional, uno por línea): nombres y apodos que debe reconocer mejor. Falta medir cuánto ayuda.
- Calidad con un WAV propio (mono, 16 kHz): `EMILY_WAV=voz.wav dist/pruebas.exe --ignored --nocapture`.

## Decisiones

- El .exe corre en Windows porque desde WSL no se alcanza el audio del sistema.
- Windows convierte el audio a mono 16 kHz (`autoconvert`).
- Cuando nada suena, Windows no entrega muestras: se rellena con silencio para conservar los tiempos.
- Mientras llega audio no se mete silencio salvo con más de 1 s de retraso: antes se colaban cortes de 0.1 s a media palabra.
- Buffer de captura de 2 s, por si la compu se atora.
- El volumen se empareja antes del modelo. Medido el 2026-12-31: con bocinas Bluetooth, bajar el volumen del sistema dejó el audio capturado en 0.0002 de pico y se perdían frases completas.
- El micrófono se abre como "comunicaciones" para que Windows quite el eco de las bocinas.
- Idioma: tinylid decide con 1.5 s de voz. Si cambió, la frase se repite en una sesión nueva. `lid::Model::detect` da una seguridad que cuenta otros idiomas, por eso se compara solo español contra inglés.

## Límites conocidos

- Frases de menos de 1.5 s se quedan con el idioma anterior, y no se cubren cambios a media frase.
- Chrome cuenta completo: cualquier página que abra el micrófono lo activa, no solo Meet.
- Silenciarse en Teams o Meet quizá no cierre el micrófono; en ese caso Emily seguiría transcribiendo la voz. Falta probarlo en una llamada.
- Falta confirmar con qué proceso abre el micrófono el Teams actual.
- No separa a las personas de la reunión.

## tinyasr

Clonado en `../tinyasr`, commit `c2e03f2`. Rust, sin dependencias, licencia Apache 2.0 (código y modelos). La detección de idioma por pausas se inspiró en `grigio/tinyasr-blood`.
