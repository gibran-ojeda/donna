# Emily

Una barrita para Windows que escucha tus reuniones, las transcribe en vivo y guarda el texto.

La idea es que puedas poner atención a la reunión y tener a la mano lo que se dijo. Todo ocurre en tu compu, solo con CPU: Emily no se conecta a internet. Si quieres, un agente puede leer la transcripción y darte sugerencias.

## Qué hace

- Transcribe lo que suena en la compu y tu micrófono ("Yo").
- Distingue a los demás por su voz: "Persona 1", "Persona 2"... Si una frase es muy corta para saberlo, dice "Reunión".
- Activa el micrófono solo mientras Teams o Chrome lo tienen abierto. En Ajustes lo puedes dejar siempre abierto, para dictar o grabar una plática en persona; ahí también separa las voces.
- Reconoce español e inglés en cada frase.
- Guarda cada frase al momento, en un archivo de texto por junta. La primera vez te pregunta en qué carpeta, y la puedes cambiar en Ajustes.

## Punto de partida

El reconocimiento de voz es de [tinyasr](https://github.com/dkaraush/tinyasr), un modelo pequeño y rápido hecho para correr en cualquier dispositivo. Para distinguir voces usa CAM++, de [WeSpeaker](https://github.com/wenet-e2e/wespeaker). Emily les pone encima la captura de audio de Windows, el guardado y la barrita.

## Cómo probarla

Necesitas Windows 11 y WSL con Docker y Git. Dentro de WSL, deja las dos carpetas juntas:

```sh
git clone --depth 1 --filter=blob:none --sparse https://github.com/dkaraush/tinyasr.git
git -C tinyasr sparse-checkout set --no-cone '/*' '!/models/*' '/models/en-es-it-pt.tzf.gz' '/models/silero_vad.onnx.gz' '/models/tinylid.bin.gz' '!/web/'
cd emily
curl -fL --create-dirs -o modelos/voxceleb_CAM++.onnx https://huggingface.co/Wespeaker/wespeaker-voxceleb-campplus/resolve/acf623ad8ca746e50baa432255cf8fc57c669c45/voxceleb_CAM++.onnx
echo "b50810498b5bcf5773d086f6993d344476bd0c88b566a41e8d801aaf8461efad  modelos/voxceleb_CAM++.onnx" | sha256sum -c
./compilar.sh
```

Luego abre `dist/emily.exe` y presiona el botón rojo. Si mueves `emily.exe` a otro lugar, pon junto a él una carpeta `modelos` con los cuatro archivos de modelos. Deja las carpetas en un disco de Windows (`/mnt/c/...`), porque el programa corre ahí.

## Que un agente te acompañe

`dist/emily-mcp.exe` es un servidor MCP: deja que Claude, Codex u otro agente lea la transcripción mientras la junta sigue. No abre puertos, encuentra solo la carpeta que elegiste en la barrita y lo único que cambia es a qué proyecto pertenece cada junta.

Se conecta una vez y sirve en todos tus proyectos. En Claude Code, desde PowerShell y con la ruta donde tengas Emily:

```powershell
claude mcp add --scope user emily -- "C:\ruta\a\emily\dist\emily-mcp.exe"
```

En la app de Claude, ve a Configuración > Desarrollador > Editar configuración, agrega esto y reinicia la app:

```json
{ "mcpServers": { "emily": { "command": "C:\\ruta\\a\\emily\\dist\\emily-mcp.exe" } } }
```

Presiona el botón rojo de Emily, abre el agente en el proyecto de esa junta y pídele: *"Conéctate a Emily, acompaña esta junta y avísame solo si hay algo que deba tener en cuenta"*.

En Emily no eliges proyecto: la junta queda ligada a aquel desde el que se conecta el agente, y al terminar se guarda en una subcarpeta con ese nombre. Si nadie se conecta, se queda sin proyecto y la puedes asignar después: *"asigna la junta de hoy a Fulano"*.

| Herramienta | Qué hace |
| --- | --- |
| `conectar` | Dice qué junta está en curso, en qué archivo y de qué proyecto. Si no tiene, la liga; si es de otro, avisa. |
| `leer` | Da lo nuevo de la junta, y espera un poco si todavía no hay nada. |
| `buscar`, `listar` | Solo en las juntas de ese proyecto. `listar` también muestra las que no tienen. |
| `asignar` | Cambia una junta de proyecto. |

- **Lo que lee el agente sí sale de tu compu**, hacia su proveedor. Sin agente conectado, todo se queda aquí.
- El servidor solo contesta cuando le preguntan: el agente tiene que seguir consultando, y cada consulta gasta de tu plan.
- **La separación por proyecto evita revolver clientes, pero no es un candado.** El agente dice en qué proyecto está, y Emily le cree. Si tiene permiso para leer tus archivos, también puede abrir las transcripciones por su cuenta.

## Antes de grabar

- **Avisa a los demás.** En muchos lugares la ley pide su consentimiento.
- **"Persona 1" es una suposición.** Puede juntar a dos personas de voz parecida o partir a una en dos. No la uses como prueba de quién dijo algo.
- **El mute no es garantía.** Si te silencias en Teams o Meet, Emily podría seguir transcribiendo tu voz.
- **Con el micrófono siempre abierto**, Emily capta a cualquiera que esté cerca mientras transcribes.
- Las transcripciones son texto sin cifrar en tu disco. Si eliges una carpeta sincronizada, como OneDrive, también se suben a la nube.

## Hacia dónde va

1. Avisos por reglas de cada proyecto: que el agente entre solo cuando digan tu nombre o un tema que te importa.
2. Capturas de pantalla según reglas: tiempo, nombres, temas o peticiones. Con ellas, "Persona 1" podrá tener su nombre.
3. Soporte para Mac y Linux.

## Desarrollo y licencia

Las reglas están en [CONTRIBUTING.md](CONTRIBUTING.md), y las decisiones técnicas, en [notas/plan.md](notas/plan.md).

Emily usa la [licencia Apache 2.0](LICENSE). Los créditos de terceros están en [NOTICE](NOTICE).

*Última actualización: 2026-12-31 — Gibran Ojeda*
