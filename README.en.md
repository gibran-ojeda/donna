# Donna

[Español](README.md) · **English**

The assistant that listens to your meetings, transcribes them live and hands them to your AI agent.

Donna turns what is said in your meetings into text, as it is said, and tells voices apart. Everything happens on your own computer: no GPU, no internet connection, and every sentence is saved right away.

Having the transcript is already useful. What makes Donna different is that it connects to the AI you already use, such as Claude or ChatGPT: your agent follows the meeting with you and helps in the moment. It lets you know when you are mentioned, writes down action items, catches you up or suggests what to answer.

## Why Donna?

After Donna, from *Suits*. Good assistants hear everything.

## What it does

- Transcribes what plays on your computer and your microphone.
- Tells other people apart by their voice. If a sentence is too short to know who said it, it is labeled "Reunión" (meeting).
- Turns the microphone on only while you are in a meeting; for now it recognizes Teams and Google Meet in Chrome. You can also keep it always on, to dictate or to record an in-person conversation.
- Recognizes Spanish and English in every sentence.
- Warns you if it hears a voice but cannot write it down, or if it is falling behind.
- Saves every sentence right away, in one text file per meeting. It asks you for a folder the first time, and you can change it in the settings.

Donna's interface is in Spanish.

## Small on purpose

Donna is built with very small models, and that is one of its strengths:

- **No GPU needed.** It runs on a laptop's processor.
- **Light on resources.** In a live test of eight and a half minutes, it used 207 MB of memory and, on average, less than one of the 16 threads of a Ryzen 7 5800H.
- **Small download.** All its models together take 67 MB, and the full download is 94 MB.
- **Works offline**, because all of that comes in the download.

In exchange, it sometimes gets uncommon words or names wrong, so confirm any important details.

## Install

For now, Donna runs only on Windows.

1. Download the `.zip` from the [latest release](https://github.com/gibran-ojeda/donna/releases/latest) and extract all of it. Keep `donna.exe` next to the `modelos` folder.
2. Open `donna.exe` and press the red button.

Windows may say that it "protected your PC", because the program is not signed. Choose *More info* and then *Run anyway*, or build it yourself.

## Connect it to your AI agent

Open Donna and paste this message into your agent: Claude Code, the Claude app, Codex, the ChatGPT app or whichever you use.

```text
Connect to Donna, my meeting assistant. It is a local MCP server, over stdio. Its program is donna-mcp.exe, in the same folder as donna.exe, which I have open right now: look for it there.

Add it to your configuration with the name donna, for all my projects. If you can't do it yourself, tell me the steps, and let me know if I need to restart you. Once connected, and every time you use Donna, start with its guia tool.
```

If your agent can't find it, open Donna's settings (**Ajustes**) and press **Copiar mensaje**: it copies the same message in Spanish, with the path already filled in.

You do this once, and it works in all your projects. Your agent has to run on your computer: web versions, such as chatgpt.com, cannot reach it.

### It already knows what to do

Donna comes with its own skill, [the guide](src/guia.md) (in Spanish), and gives it to the agent when it connects. It explains how to follow a meeting, how it can help you, and when to speak up or stay quiet.

Your agent brings the rest, because it already knows you: what you like to be called, your projects and your people. Donna stores none of that.

### In a meeting

Press Donna's red button, open your agent in that meeting's project and say: *"Connect to Donna and join me in this meeting"*. It will tell you how it can help, and you choose.

You don't pick a project in Donna: the meeting is linked to the one your agent connects from, and when it ends it is saved in a subfolder with that name. If nobody connects, the meeting has no project, and you can assign it later: *"assign today's meeting to Acme"*.

### Good to know

- **What the agent reads does leave your computer**, to its provider. With no agent connected, everything stays here.
- While it follows a meeting, the agent checks with Donna every few seconds, and that uses up your plan.
- **Separating by project keeps clients from getting mixed up, but it is not a lock.** The agent says which project it is in, and Donna believes it. If it is allowed to read your files, it can also open the transcripts on its own.

## Before you record

- **Tell the others.** In many places the law requires their consent.
- **Who is speaking is a guess.** Donna may merge two people with similar voices or split one person in two. Don't use it as proof of who said something.
- **Mute is no guarantee.** If you mute yourself in Teams or Meet, Donna could keep transcribing your voice.
- **With the microphone always on**, Donna picks up anyone nearby while you transcribe.
- Transcripts are unencrypted text on your disk. If you choose a synced folder, such as OneDrive, they are also uploaded to the cloud.

## Build it

You need Git, Docker and a Linux terminal:

```sh
git clone https://github.com/gibran-ojeda/donna.git
cd donna
./preparar.sh     # downloads tinyasr next to this folder, and the models
./compilar.sh     # leaves the programs in dist/
./empaquetar.sh   # makes the same .zip that is released
```

The result is for Windows, so that is where you open it.

The rules for contributing are in [CONTRIBUTING.md](CONTRIBUTING.md), and the technical decisions in [notas/plan.md](notas/plan.md), both in Spanish.

## Roadmap

- [ ] Rules per project: the agent asks what matters to you in each one, and speaks up only when your name or those topics come up.
- [ ] Screenshots based on rules: time, names, topics or requests. With them, Donna will be able to put a name to each voice.
- [ ] Donna on Linux, ready to install.
- [ ] Donna on Mac.

## Acknowledgments

Donna exists thanks to two open-weight models, small enough to run on a laptop's processor:

- **[tinyasr](https://github.com/dkaraush/tinyasr)** turns voice into text. It is a small, fast model made to run on any device.
- **CAM++**, from [WeSpeaker](https://github.com/wenet-e2e/wespeaker), takes the fingerprint of each voice, to tell who is speaking.

Donna does the rest: capturing Windows audio, saving, the bar on your screen and the connection to your agent. Other credits and licenses are in [NOTICE](NOTICE).

## License

[Apache 2.0](LICENSE).

*Last updated: 2026-12-31 — Gibran Ojeda*
