# Donna: plan y notas

Mini app que escucha el audio de las reuniones, lo transcribe y lo va guardando en tiempo real.

## Alcance uno (MVP): solo audio

- Audio de la compu (WASAPI loopback) y micrófono, cada uno en su pista: "Persona N" (o "Reunión" si no se sabe quién) y "Yo".
- El micrófono se capta solo mientras Teams o Chrome (Meet) lo tengan abierto, o siempre, si así se elige en Ajustes.
- Transcripción en vivo con tinyasr, en CPU. Español e inglés, reconocidos en cada frase.
- Barrita flotante. Cada frase se guarda al momento en `<fecha>.txt`, en la carpeta elegida.

Después, fuera de este alcance: capturas de pantalla por reglas (tiempo, nombres, apodos, temas, peticiones) y ponerle nombre a cada "Persona N" a partir de la ventana de la reunión.

## Uso

- Compilar, desde Linux o WSL: `./compilar.sh`. Revisar las reglas: `./revisar.sh`. Rust y mingw viven en la imagen de Docker `donna-build`.
- Abrir `dist/donna.exe`. Usa la carpeta `modelos` que tenga junto; si no hay, `../tinyasr/models` y `modelos/voxceleb_CAM++.onnx`, que baja `./preparar.sh`.
- `dist/donna-cli.exe --ayuda` hace lo mismo en la terminal; `donna-cli microfono` dice qué app usa el micrófono.
- `dist/donna-mcp.exe [carpeta]`: servidor MCP sobre la carpeta elegida. Cómo conectarlo está en el README.
- `nombres.txt` (opcional, uno por línea): nombres y apodos que debe reconocer mejor. Falta medir cuánto ayuda.
- Calidad con un WAV propio (mono, 16 kHz): `DONNA_WAV=voz.wav dist/pruebas.exe --ignored --nocapture`.

## Decisiones

- El proyecto se llamó Emily hasta la 1.0.0, que nunca fue pública.
- El MCP sigue por stdio y no en un puerto: lo abre el agente, sirve aunque la barrita esté cerrada y ninguna página ni programa de la compu puede leer las juntas por la red. Además, los conectores por dirección de Claude salen de su nube y no alcanzan esta compu. La barrita copia un mensaje con la ruta del programa, y el agente se conecta solo.
- La skill es `src/guia.md` y se entrega con la herramienta `guia`, porque las herramientas las entienden todos los agentes. Es general: lo que cada agente sabe de su usuario no pasa por Donna.
- El .exe corre en Windows porque desde WSL no se alcanza el audio del sistema.
- Windows convierte el audio a mono 16 kHz (`autoconvert`).
- Cuando nada suena, Windows no entrega muestras: se rellena con silencio para conservar los tiempos.
- Mientras llega audio no se mete silencio salvo con más de 1 s de retraso: antes se colaban cortes de 0.1 s a media palabra.
- Buffer de captura de 2 s, por si la compu se atora.
- El volumen se empareja antes del modelo. Medido el 2026-12-31: con bocinas Bluetooth, bajar el volumen del sistema dejó el audio capturado en 0.0002 de pico y se perdían frases completas.
- El micrófono se abre como "comunicaciones" para que Windows quite el eco de las bocinas.
- Idioma: tinylid decide con 1.5 s de voz. Si cambió, la frase se repite en una sesión nueva. `lid::Model::detect` da una seguridad que cuenta otros idiomas, por eso se compara solo español contra inglés.
- Huella de voz: CAM++ (Apache 2.0, 29 MB) con tract, un motor de ONNX en Rust puro. Las bandas de frecuencia se calculan aquí, igual que Kaldi; las huellas coinciden con las de onnxruntime hasta la cuarta cifra.
- Parecido mínimo 0.4 para ser la misma persona. Medido el 2026-12-31 con cuatro conversaciones públicas: con 0.4 a 0.5 acierta en dos y junta a las dos personas de una tercera, que comparten cuarto; con 0.55 las separa, pero inventa personas en las otras.
- En vivo en la laptop (16 hilos), con un minuto de cuatro voces: 0.7 núcleos en promedio, cerca del 4 % del procesador, y 145 MB de memoria. Una de once frases etiquetadas quedó con la persona equivocada.
- A quien se le han oído menos de 2.5 s basta parecerse 0.25: con una huella tan corta, el "hola, hola" del principio contaba como otra persona. En cinco grabaciones de prueba no juntó a nadie más.
- Si se oyen 3 s de voz y no sale ni una palabra, el audio pendiente se repite en español e inglés, y sigue el que saque más texto. Antes, un idioma mal reconocido podía dejar a Donna muda: el idioma se revisa al terminar una frase, y sin texto no terminaba ninguna. Medido el 2026-12-31 con una plática en inglés atorada en español: antes salían 5 de 11 frases, dos de ellas mal; ahora, las 11. Si tampoco así sale texto, la barrita avisa.
- Dar de alta a alguien pide 1.5 s de voz. Una frase más corta que no se parece a nadie dice "Reunión", en vez de adivinar.
- MCP escrito a mano sobre stdio: son pocos mensajes, y las librerías que hay traen `tokio`, que `deny.toml` bloquea. Habla la versión 2026-07-28 y las anteriores, porque los agentes todavía usan ambas.
- `leer` espera hasta 30 s a que haya algo nuevo, para no gastar consultas vacías. El agente lleva la cuenta con `desde`; el servidor no la guarda.
- Una frase a medio guardar no se entrega hasta que está completa.
- Los ajustes viven en `~/.donna/ajustes.json`, no en `AppData`: las apps empaquetadas de Windows, como la de Claude, pueden ver su propia copia de `AppData`, y el MCP no se enteraría de los cambios. Si no se ha elegido carpeta, se sugiere `transcripciones/` del proyecto, si existe, o `~/Donna`.
- Micrófono siempre abierto: las voces se numeran junto con las de la compu, para que "Persona 2" sea una sola. Lo que no se distingue dice "Micrófono". Medido el 2026-12-31 con dos conversaciones públicas a las que se les agregó eco de cuarto y ruido: separó bien a las dos personas, salvo una frase, y las frases cortas quedaron sin persona. Falta probarlo con gente real.
- Proyectos: el MCP deja la etiqueta en `<junta>.proyecto` y Donna mueve la junta a su subcarpeta al terminar, para no cambiarle la ruta a quien la esté siguiendo. Si Donna se cierra de golpe, la acomoda la siguiente vez que grabe.
- Donna anota qué escribe en `.en-curso.json` y mantiene bloqueado `.en-curso.lock`. Con el candado, el MCP distingue una junta en curso de un registro viejo, y dos Donna no escriben en la misma carpeta.
- En la carpeta elegida solo se leen y mueven archivos con el nombre que pone Donna (`2026-12-31_02-45-10.txt`), por si se elige una que ya tiene otras cosas.

## Límites conocidos

- Frases de menos de 1.5 s se quedan con el idioma anterior, y no se cubren cambios a media frase.
- Chrome cuenta completo: cualquier página que abra el micrófono lo activa, no solo Meet.
- Silenciarse en Teams o Meet quizá no cierre el micrófono; en ese caso Donna seguiría transcribiendo la voz. Falta probarlo en una llamada.
- Falta confirmar con qué proceso abre el micrófono el Teams actual.
- Personas: una frase tiene una sola etiqueta, aunque dos hablen encima. Las voces parecidas grabadas con el mismo micrófono se pueden juntar.
- Las huellas viven solo en memoria: "Persona 1" de una reunión no es la misma de la siguiente.
- La huella se probó con voces reales en inglés y chino, y sintéticas en español. Falta una reunión real en español.

## tinyasr

Clonado en `../tinyasr`, commit `c2e03f2`. Rust, sin dependencias, licencia Apache 2.0 (código y modelos). La detección de idioma por pausas se inspiró en `grigio/tinyasr-blood`.
