<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/readme-hero-dark.png">
    <img src="docs/assets/readme-hero-light.png" alt="Bolo — Dictate into any app on your Mac" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://anwar.bd/bolo/">Website</a> ·
  <a href="#install">Install</a> ·
  <a href="#see-it-in-action">Watch the demo</a> ·
  <a href="LICENSE">MIT license</a>
</p>

# Bolo

Dictation from the macOS menu bar or the Windows and Linux system tray. Press a shortcut, speak, and put the transcript into your text field.
Speech becomes text on your own computer with small [TinyASR](https://github.com/dkaraush/tinyasr) models, or with ChatGPT if you prefer.
Use it with T3 Code, Codex CLI, your editor, or another app. It never submits the text for you.

I built this after moving from the Codex app to T3 Code and missing ChatGPT's dictation workflow.
Local models need no account and work offline. The ChatGPT option uses your existing sign-in through Codex CLI and needs no separate API key.

> Independent project. Not affiliated with OpenAI, Telegram or T3 Code. The ChatGPT option uses a private endpoint that can change. Access and limits can vary by account.

## See it in action

[Watch or download the MP4](docs/media/Bolo-Promo.mp4).
This is a staged promo with synthetic speech by [ElevenLabs](https://elevenlabs.io/), not a transcription benchmark.
Keyboard footage: [Designed by Magnific](https://www.magnific.com/). [All media credits](THIRD_PARTY_NOTICES.md).

## Install

Download Bolo 1.0.0 for your desktop.

| Platform | Installer |
| --- | --- |
| macOS · Apple Silicon and Intel | [Download DMG](https://github.com/anwarulislam/bolo/releases/download/v1.0.0/Bolo.dmg) |
| Windows · x86-64 | [Download setup EXE](https://github.com/anwarulislam/bolo/releases/download/v1.0.0/Bolo-Setup-x86_64.exe) |
| Ubuntu / Debian | [AMD64](https://github.com/anwarulislam/bolo/releases/download/v1.0.0/Bolo-linux-amd64.deb) · [ARM64](https://github.com/anwarulislam/bolo/releases/download/v1.0.0/Bolo-linux-arm64.deb) |

The macOS app and disk image are ad hoc signed and unnotarized.

Portable archives and SHA-256 checksums are on the [1.0.0 release page](https://github.com/anwarulislam/bolo/releases/tag/v1.0.0).

Local dictation needs one model download of about 30–40 MB per language group, then no internet access. The ChatGPT option needs internet access and a file-backed sign-in through Codex CLI. macOS requires version 13 or later. Windows uses the system WebView2 runtime. Linux uses GTK 3 and WebKitGTK 4.1. [Build and installation instructions for each platform](docs/BUILDING.md).

1. Open the DMG on macOS. On Windows, open `Bolo-Setup-x86_64.exe` and click **Install**. Setup lists missing Visual C++ and WebView2 runtimes and downloads them from Microsoft. On Ubuntu or Debian, open the `.deb` for your architecture in the software installer and click **Install**. Launch Bolo from your applications menu.
2. Download a speech model for your language. To use ChatGPT instead, select it and sign in or reuse your existing session.
3. Allow microphone access. On macOS, grant Accessibility access for automatic paste. On Wayland, use Ctrl+V to paste.
4. Choose a shortcut and try the practice recording.

## A small tool that stays out of the way

- Local speech models for more than 60 languages. Find yours in **Settings → Models**, then download, switch or delete models there. Accuracy differs between languages.
- Push to talk is on by default. Hold either **Option (⌥)** key on macOS or **Alt** key on Windows and X11 on its own, speak when the listening bar appears, and release to transcribe. You can turn this off in **Settings → Shortcut**.
- A configurable global shortcut. Click the hotkey in Settings → Shortcut to record a new one. You can record a key combination, hold multiple modifiers together, or tap two modifiers in sequence. Use × to clear the binding. Bolo remembers the side and order, such as **Double Right Command** or **Left Option → Right Option**. The default is two taps of **Right Command** on macOS, **Right Windows** on Windows, or **Right Super** on X11. Wayland uses **Ctrl+Alt+Space** through the desktop shortcut dialog.
- A compact recording pill with input level, elapsed time, cancel and stop.
- Automatic paste on macOS, Windows and X11. For manual paste use **Command–V** on macOS or **Ctrl+V** on Windows and Linux.
- Onboarding with permission recovery and an in-app practice step.
- System, Light and Dark themes, seven accent colors and top or bottom pill placement.
- Optional sound cues and launch at login. Launch at login starts off.
- Short result notices that fade away. Local transcript history with copy and delete controls.

History saves successful transcriptions on this computer with their date, time, and known destination app. Copy any entry, delete one, or clear all.
With a local model, audio stays on your computer. With ChatGPT selected, audio goes to ChatGPT. Bolo never switches between them by itself. [Read the privacy notes](docs/PRIVACY.md).

## Build from source

For development, install Rust with [rustup](https://rustup.rs) and the [native prerequisites](docs/BUILDING.md), then run `cargo run --locked -- --show-settings` from the project directory.

To package Windows or Linux, run `python scripts/package-desktop.py --installer` on Windows or `python3 scripts/package-desktop.py --installer` on Debian or Ubuntu. The installer and portable archive appear in `dist`. The packager checks that the unpacked application and its bundled files fit within 3,000,000 bytes. The system webview and other OS libraries are separate.

On macOS, install Xcode Command Line Tools and Python 3, then run:

```sh
cargo test --locked
./scripts/build.sh --install
```

The app appears in `~/Applications/Bolo.app`.
To build both Apple Silicon and Intel support, run `./scripts/build.sh --universal`.
Local builds use ad hoc signing by default. Keep a stable certificate across updates if you need persistent permission grants.
[Build and release details](docs/RELEASING.md).

## Questions

**Do I need an account or API key?** No. Local models need neither. The ChatGPT option reuses the file-backed session from Codex CLI.

**Does it work with every ChatGPT subscription?** This is not verified. The private endpoint can restrict access or change behavior.

**Does ChatGPT need to be running?** No. Codex CLI supplies the shared session.

**Does it work offline?** Yes, with a local model. Only the model download needs internet access.

**Where are the models?** In the Hugging Face cache, usually `~/.cache/huggingface/hub`, where other tools can use them too. They come from [TelegramMessenger/TinyASR](https://huggingface.co/TelegramMessenger/TinyASR).

**Can I use Command–Space?** Yes, if Spotlight and other apps release that shortcut. The app checks conflicts before saving it.

**Why does Accessibility still show as missing?** A changed local signature can invalidate an old grant. See [troubleshooting](docs/TROUBLESHOOTING.md).

## Project

[How it works](docs/ARCHITECTURE.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Privacy](docs/PRIVACY.md)

The app code is [MIT licensed](LICENSE). Third-party assets keep their original terms.
ChatGPT and OpenAI are trademarks of OpenAI. T3 Code belongs to its respective owners.
