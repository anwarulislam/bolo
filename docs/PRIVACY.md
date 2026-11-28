# Privacy

Bolo has no developer-operated server, analytics, or account database.
Transcription requires an internet connection and sends recorded audio to ChatGPT.
It does not run an offline speech model.

| Data | Where it goes |
| --- | --- |
| Audio | A temporary folder for the current user, then ChatGPT for transcription |
| ChatGPT session | The existing Codex CLI configuration for the current user |
| Transcript | The selected text field, or your clipboard for manual paste |
| Transcript history | `history.json` in the Bolo data directory below |
| Preferences | macOS preferences, or `settings.json` in the Bolo data directory on Windows and Linux |

The data directory is `~/Library/Application Support/Bolo` on macOS, `%LOCALAPPDATA%\Bolo` on Windows and `$XDG_DATA_HOME/Bolo` on Linux (default `~/.local/share/Bolo`).

The app removes owned audio files after successful transcription, cancellation, and normal cleanup.
A failed request can keep its audio for Retry until another recording starts or the app quits.
A crash can leave temporary files until the system removes them.
Successful transcriptions are saved locally with their date, time, and delivery result.
When paste keystrokes are sent to a known app, history includes its name. The app cannot confirm whether that app accepted the text.
Practice transcriptions, failed requests, and cancelled recordings are not saved.
Use **History** to copy a transcript, delete one entry, or clear all entries.
History is not uploaded by Bolo. History uses your user profile and can be included in system backups. Audio is not kept in history.
ChatGPT's handling of uploaded audio is subject to your account settings and OpenAI's policies.

Microphone access permits recording after you start dictation.
On macOS, Accessibility access permits automatic paste. You can decline it and paste with Command–V instead.
Windows and X11 verify the focused destination before sending Ctrl+V. On Wayland, use Ctrl+V yourself. The app rechecks permissions when you return from Settings.

The website's interactive preview runs in your browser with fixed sample text.
It does not record or upload audio. Its video is a staged demonstration, not an accuracy benchmark.
