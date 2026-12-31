# Emily

Una barrita para Windows que escucha tus reuniones, las transcribe en vivo y guarda el texto.

La idea es que puedas poner atención a la reunión y tener a la mano lo que se dijo. Todo ocurre en tu compu, solo con CPU: Emily no se conecta a internet.

## Qué hace

- Transcribe lo que suena en la compu ("Reunión") y tu micrófono ("Yo").
- Activa el micrófono solo mientras Teams o Chrome lo tienen abierto.
- Reconoce español e inglés en cada frase.
- Guarda cada frase al momento, en `transcripciones/<fecha>.txt`.

## Punto de partida

El reconocimiento de voz es de [tinyasr](https://github.com/dkaraush/tinyasr), un modelo pequeño y rápido hecho para correr en cualquier dispositivo. Emily le pone encima la captura de audio de Windows, el guardado y la barrita.

## Cómo probarla

Necesitas Windows 11 y WSL con Docker y Git. Dentro de WSL, deja las dos carpetas juntas:

```sh
git clone --depth 1 --filter=blob:none --sparse https://github.com/dkaraush/tinyasr.git
git -C tinyasr sparse-checkout set --no-cone '/*' '!/models/*' '/models/en-es-it-pt.tzf.gz' '/models/silero_vad.onnx.gz' '/models/tinylid.bin.gz' '!/web/'
cd emily
./compilar.sh
```

Luego abre `dist/emily.exe` y presiona el botón rojo. Deja las carpetas en un disco de Windows (`/mnt/c/...`), porque el programa corre ahí.

## Antes de grabar

- **Avisa a los demás.** En muchos lugares la ley pide su consentimiento.
- **El mute no es garantía.** Si te silencias en Teams o Meet, Emily podría seguir transcribiendo tu voz.
- Las transcripciones son texto sin cifrar en tu disco.

## Hacia dónde va

1. Distinguir quién habla: primero "Persona 1" y "Persona 2", después con nombre.
2. Un MCP local para que Claude, Codex u otro agente lea la transcripción durante la reunión y te sugiera qué tener en cuenta. Será opcional, porque el texto que lea el agente sí saldría a su servicio.
3. Capturas de pantalla según reglas: tiempo, nombres, temas o peticiones.

## Desarrollo y licencia

Las reglas están en [CONTRIBUTING.md](CONTRIBUTING.md), y las decisiones técnicas, en [notas/plan.md](notas/plan.md).

Emily usa la [licencia Apache 2.0](LICENSE). Los créditos de terceros están en [NOTICE](NOTICE).

*Última actualización: 2026-12-31 — Gibran Ojeda*
