# Donna

**Español** · [English](README.en.md)

La asistente que escucha tus reuniones, las transcribe en vivo y se las pasa a tu agente de IA.

Donna convierte en texto lo que se dice en tus juntas, mientras se dice, y distingue quién habla. Todo pasa en tu propia compu: no necesita GPU, no se conecta a internet y cada frase queda guardada al momento.

Tener la transcripción ya es una ventaja. Lo que la hace distinta es que se conecta con la IA que ya usas, como Claude o ChatGPT: tu agente sigue la junta contigo y te ayuda en ese momento. Te avisa si te mencionan, apunta los pendientes, te pone al corriente o te sugiere qué contestar.

## ¿Por qué Donna?

Por Donna, la de *Suits*. Las buenas asistentes escuchan todo.

## Qué hace

- Transcribe lo que suena en la compu y tu micrófono.
- Distingue a los demás por su voz. Si una frase es muy corta para saber de quién es, dice "Reunión".
- Activa el micrófono solo mientras estás en una reunión; por ahora reconoce Teams y Google Meet en Chrome. También lo puedes dejar siempre abierto, para dictar o grabar una plática en persona.
- Reconoce español e inglés en cada frase.
- Avisa si oye voz y no logra escribirla, o si se está atrasando.
- Guarda cada frase al momento, en un archivo de texto por junta. La primera vez te pregunta en qué carpeta, y la puedes cambiar en Ajustes.

## Chiquita a propósito

Donna está hecha con modelos muy pequeños, y esa es una de sus ventajas:

- **No necesita GPU.** Corre en el procesador de una laptop.
- **Gasta poco.** En una prueba en vivo de 8 minutos y medio usó 207 MB de memoria y, en promedio, menos de uno de los 16 hilos de un Ryzen 7 5800H.
- **Pesa poco.** Todos sus modelos juntos ocupan 67 MB, y la descarga completa, 94 MB.
- **Funciona sin internet**, porque todo eso ya viene en la descarga.

A cambio, a veces se equivoca en palabras o nombres poco comunes. Por eso conviene confirmar los datos importantes.

## Cómo instalarla

Por ahora, Donna funciona solo en Windows.

1. Baja el `.zip` de la [última versión](https://github.com/gibran-ojeda/donna/releases/latest) y descomprímelo completo. No separes `donna.exe` de la carpeta `modelos`.
2. Abre `donna.exe` y presiona el botón rojo.

Windows puede avisar que "protegió su PC", porque el programa no está firmado. Elige *Más información* y luego *Ejecutar de todas formas*, o compílala tú.

## Conéctala a tu agente de IA

Abre Donna y pega este mensaje en tu agente: Claude Code, la app de Claude, Codex, la app de ChatGPT o el que uses.

```text
Conéctate a Donna, mi asistente de juntas. Es un servidor MCP local, por stdio. Su programa es donna-mcp.exe y está en la misma carpeta que donna.exe, que ahora tengo abierto: búscalo ahí.

Agrégalo a tu configuración con el nombre donna, para todos mis proyectos. Si no puedes hacerlo tú, dime los pasos, y avísame si tengo que reiniciarte. Cuando quede conectado, y cada vez que uses Donna, empieza por su herramienta guia.
```

Si tu agente no la encuentra, en **Ajustes** de Donna presiona **Copiar mensaje**: es el mismo, con la ruta ya puesta.

Se hace una sola vez y sirve en todos tus proyectos. Tu agente tiene que correr en tu compu: las versiones web, como chatgpt.com, no la alcanzan.

### Ya sabe qué hacer

Donna trae su propia skill, [la guía](src/guia.md), y se la da al agente cuando se conecta. Le explica cómo seguir una junta, en qué te puede ayudar y cuándo conviene hablar o quedarse callado.

Lo demás lo pone tu agente, que ya te conoce: cómo te gusta que te digan, tus proyectos y tu gente. Donna no guarda nada de eso.

### En una junta

Presiona el botón rojo de Donna, abre tu agente en el proyecto de esa junta y dile: *"Conéctate a Donna y acompáñame en esta junta"*. Te dirá en qué puede ayudarte, y tú eliges.

En Donna no eliges proyecto: la junta queda ligada a aquel desde el que se conecta el agente, y al terminar se guarda en una subcarpeta con ese nombre. Si nadie se conecta, se queda sin proyecto y la puedes asignar después: *"asigna la junta de hoy a Fulano"*.

### Lo que conviene saber

- **Lo que lee el agente sí sale de tu compu**, hacia su proveedor. Sin agente conectado, todo se queda aquí.
- Mientras acompaña una junta, el agente consulta a Donna cada pocos segundos, y eso gasta de tu plan.
- **La separación por proyecto evita revolver clientes, pero no es un candado.** El agente dice en qué proyecto está, y Donna le cree. Si tiene permiso para leer tus archivos, también puede abrir las transcripciones por su cuenta.

## Antes de grabar

- **Avisa a los demás.** En muchos lugares la ley pide su consentimiento.
- **Quién habla es una suposición.** Donna puede juntar a dos personas de voz parecida o partir a una en dos. No la uses como prueba de quién dijo algo.
- **El mute no es garantía.** Si te silencias en Teams o Meet, Donna podría seguir transcribiendo tu voz.
- **Con el micrófono siempre abierto**, Donna capta a cualquiera que esté cerca mientras transcribes.
- Las transcripciones son texto sin cifrar en tu disco. Si eliges una carpeta sincronizada, como OneDrive, también se suben a la nube.

## Cómo compilarla

Necesitas Git, Docker y una terminal de Linux:

```sh
git clone https://github.com/gibran-ojeda/donna.git
cd donna
./preparar.sh     # baja tinyasr junto a esta carpeta, y los modelos
./compilar.sh     # deja los programas en dist/
./empaquetar.sh   # arma el mismo .zip que se publica
```

Lo que sale es para Windows, así que se abre ahí.

Las reglas para colaborar están en [CONTRIBUTING.md](CONTRIBUTING.md), y las decisiones técnicas, en [notas/plan.md](notas/plan.md).

## Hacia dónde va

- [ ] Reglas por proyecto: que el agente te pregunte qué te importa en cada uno, y entre solo cuando digan tu nombre o toquen esos temas.
- [ ] Capturas de pantalla según reglas: tiempo, nombres, temas o peticiones. Con ellas, Donna podrá ponerle nombre a cada voz.
- [ ] Donna en Linux, lista para instalar.
- [ ] Donna en Mac.

## Reconocimientos

Donna existe gracias a dos modelos de pesos abiertos, tan pequeños que corren en el procesador de una laptop:

- **[tinyasr](https://github.com/dkaraush/tinyasr)** convierte la voz en texto. Es un modelo pequeño y rápido, hecho para correr en cualquier dispositivo.
- **CAM++**, de [WeSpeaker](https://github.com/wenet-e2e/wespeaker), saca la huella de cada voz, para distinguir quién habla.

Donna pone lo demás: la captura de audio de Windows, el guardado, la barrita y la conexión con tu agente. Los otros créditos y licencias están en [NOTICE](NOTICE).

## Licencia

[Apache 2.0](LICENSE).

*Última actualización: 2026-12-31 — Gibran Ojeda*
