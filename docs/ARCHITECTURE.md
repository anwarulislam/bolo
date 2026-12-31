# How Bolo works

Bolo is a Rust desktop dictation app. On macOS, AppKit owns its menu, windows and nonactivating recording panel. WKWebView displays the locally packaged interface. Windows and Linux display the same Rust-generated views through Wry, using WebView2 and WebKitGTK respectively.
Speech recognition runs inside the app with TinyASR, or through ChatGPT. The app does not include a model, only the code that runs one.
It does not contain extracted ChatGPT application code. The ChatGPT option sends a request shaped like the transcription request observed in the ChatGPT desktop app.

1. The configured global shortcut starts microphone capture. macOS uses AVFoundation. Windows and Linux use CPAL. Holding Option on macOS or Alt on Windows and X11 also starts push-to-talk.
2. Releasing the held modifier ends a push-to-talk recording. A second shortcut press ends a toggle recording.
3. The chosen engine receives the audio: the local model, or ChatGPT over HTTPS using libcurl.
4. The result becomes a transcript.
5. The app pastes it into the original app, or copies it for manual paste.

`src/service.rs` selects the engine. `src/local.rs` runs a local model and `src/models.rs` lists, downloads, checks and deletes models.
`src/auth.rs` and `src/transcript.rs` handle sign-in and transcript processing.
`src/model.rs` owns the active recording, cancellation, retry and clipboard lease.
`src/desktop.rs`, `src/windows.rs` and `src/views.rs` connect it to the menu, settings, setup and recording pill. Windows and Linux use the desktop shell and OS integration in `src/portable/`. All three platforms share `src/views.rs`, the UI resources, and the dictation controller.

## Local models

`vendor/tinyasr` holds the TinyASR source at a fixed commit. [VENDORED.md](../vendor/tinyasr/VENDORED.md) lists the changes.
The catalog in `src/models.rs` pins one revision of `TelegramMessenger/TinyASR` with the size and SHA-256 of each file.
Downloads use the standard Hugging Face cache layout and resume after an interruption. `HF_HUB_CACHE`, `HF_HOME` and `XDG_CACHE_HOME` change its location. On macOS, an app opened from Finder does not see variables set only in your shell.
The model loads when a recording starts and leaves memory after five idle minutes.

A model can stop before the end of a recording. Bolo compares the recognized words with the parts of the audio that contain speech, and transcribes missed parts again.
If speech is still missing, it delivers the text, shows a warning, and keeps the audio for Retry.

## ChatGPT

Sign-in and token renewal use the installed Codex CLI app-server protocol.
Bolo reads the resulting file-backed ChatGPT session. API-key authentication is not supported.
The current implementation does not read Codex sessions stored only in the macOS Keychain.

The service route is `https://chatgpt.com/backend-api/transcribe`.
It is private, undocumented for this use, and can change.
The project does not guarantee access on every plan or for every account.

## Recording pill

On macOS, the recording pill fades and resizes. Reduce Motion shortens the fade and disables animated resizing.
Result notices disappear automatically. Recovery actions stay in the menu bar or system tray.

## Local history

The main-thread controller serializes changes to the History page through `src/history.rs`.
The repository writes a versioned JSON document through a private temporary file and an atomic replacement.
Entries contain the exact text, completion time, and delivery result. They do not contain audio, window titles, document paths, or account data.
Normal dictation saves once after delivery. Practice, errors, and cancellation before a result do not create entries. Copying an old result does not duplicate it.
The app waits for pending delivery and history writes before normal quit.
