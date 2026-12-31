# Troubleshooting

## Speech models

**Download failed.** Select **Download** again. Bolo continues from where it stopped.

**Some speech was not recognized.** Select **Retry**, or try another model that covers your language. English is in two models. Speak close to the microphone, because noise and unclear speech lower the accuracy.

**Wrong language.** Models that cover several languages show **I speak** in **Settings → Models**. Select the language you are speaking.

**Models take up space.** Delete them in **Settings → Models**. They are in the Hugging Face cache, usually `~/.cache/huggingface/hub`.

## Sign-in

This applies only when ChatGPT is selected in **Settings → Models**.

Install [Codex CLI](https://developers.openai.com/codex/cli/) before starting browser sign-in.
Bolo checks `/opt/homebrew/bin`, `/usr/local/bin`, `~/.local/bin` and the app's PATH for `codex`.
If a custom installation is not found, place the executable in one of those locations, then reopen the app.

Select **Sign in with ChatGPT** in the app. The flow uses Codex CLI's browser login.
The current build reads file-backed sessions in `~/.codex/auth.json`, or the directory set by `CODEX_HOME`.
It does not read keychain-only sessions. Do not paste access tokens into issues or send them to the maintainer.

If an account request fails after sign-in, try signing in again.
The private transcription endpoint can reject accounts or change. A subscription does not guarantee access to this third-party client.

## Microphone

Open **System Settings → Privacy & Security → Microphone** and enable Bolo.
Return to the app to refresh its status.
If macOS did not yet list the app, select **Allow** inside Bolo to request access.

## Accessibility and paste

Accessibility is optional. Choose manual paste to copy text and paste it with Command–V.
For automatic paste, enable Bolo in **System Settings → Privacy & Security → Accessibility**.
Return to the app, or select its refresh button.
The status check also tries a read-only Accessibility request if macOS has not refreshed its trust flag.

A local rebuild can change an ad hoc signature. macOS can keep an old switch on while rejecting the new build.
In that case, remove the old Bolo entry from Accessibility and add the current app again.
Quit and reopen the app after macOS applies the change.
For repeated local builds, use the same valid signing certificate. An ad hoc signature changes with the executable.
Do not reset all privacy permissions or disable macOS protections.

Paste can fall back to copy if the destination app, focus, or clipboard changes during a recording.
This protects newer clipboard content and avoids sending text to the wrong app.
Use **Copy Last Transcript** from the menu bar to recover the last result.

## Shortcut

Use **Settings → Shortcut → Test** to check receipt without recording.
Command–Space often belongs to Spotlight or another app.
Change that competing shortcut, or select a different shortcut in Bolo.
Bolo starts with two taps of Right Command. Choose the two right Command keycaps to restore that binding. The **Default** preset selects two taps of Fn/Globe. If Apple Dictation also opens with that gesture, choose a different Dictation shortcut in System Settings → Keyboard.

## Download and installation

Download the official GitHub release. Open the DMG and drag Bolo to Applications.
Eject the image, then open the installed copy.

If macOS shows a verification warning, ignore it and open **System Settings → Privacy & Security → Open Anyway**.
You can also [build from source](../README.md#build-from-source).

## Diagnostics

```sh
"/Applications/Bolo.app/Contents/MacOS/Bolo" --diagnose
```

Review the output before sharing it. It does not print account credentials.
A command launched from a terminal can have a different macOS privacy context from a Finder-launched app.
Check permission behavior in the actual installed app as well.

## History

Successful transcriptions appear in **Settings → History**, newest first.
Copy an entry, delete one entry, or use **Clear all**. Deletion requires confirmation.
The app saves local dates and times. It shows the destination name when paste keystrokes were sent to a known app.
A manual paste cannot be tracked.

If History reports a save error, keep Bolo open and select **Try again**.
An unreadable history file is kept intact. Bolo does not replace it with an empty history.
