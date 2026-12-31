# Build Bolo

Run the commands from the repository root with Rust from [rustup](https://rustup.rs). `rust-toolchain.toml` pins the compiler version, and rustup installs it when needed. Packaging also needs Python 3.

## Platform prerequisites

- **macOS** requires macOS 13 or later and Xcode Command Line Tools. It uses AppKit and WKWebView.
- **Windows** needs the Rust MSVC toolchain, Visual Studio Build Tools with Desktop development with C++, the Windows SDK, and the Evergreen WebView2 Runtime. [Microsoft WebView2 downloads](https://developer.microsoft.com/microsoft-edge/webview2/).
- **Linux** needs a graphical session, GTK 3, WebKitGTK 4.1, a working default ALSA input and a tray host for the tray menu. PulseAudio and PipeWire microphones work through their ALSA integration. On Debian 13 and Ubuntu 24.04 install the build dependencies below.

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev \
  libayatana-appindicator3-dev libasound2-dev libcurl4-openssl-dev libxdo-dev \
  libxtst-dev libdbus-1-dev
```

## Size-optimized release builds

`scripts/release_build.py` compiles every release executable, including the ones in the packages below. It builds Rust's standard library again for size, which makes room for speech recognition within the 3 MB limit. Cargo still calls this unstable, so the script sets `RUSTC_BOOTSTRAP=1` for the pinned compiler. Crash messages in these builds leave out the source line. It needs rustup and the `rust-src` component. A plain `cargo build --release` also works but gives a larger executable.

To change the compiler, edit `rust-toolchain.toml`, build every package and run the tests.

## Development build

Build the debug executable and run the tests after a code change.

```sh
cargo build --locked
cargo test --locked
```

To launch the debug build with Settings open, first quit any running copy of Bolo from its menu bar icon so it releases the global shortcut. Then start the app.

```sh
cargo run --locked -- --show-settings
```

Run diagnostics without opening a window.

```sh
cargo run --locked -- --diagnose
```

For end-to-end testing of microphone permission, Accessibility, and automatic paste, use the app bundle below. macOS can assign a different permission context to an executable launched from Terminal.

## Windows and Linux packages

On x64 Windows, install NSIS 3 and run the following in PowerShell with the x64 MSVC toolchain.

```powershell
python scripts/package-desktop.py --installer
```

Open `dist/Bolo-Setup-x86_64.exe` and click **Install**. Setup checks both runtime registrations before launching Bolo, verifies Microsoft’s signature on each downloaded installer, and adds a Start menu shortcut. Windows may ask for administrator approval for Visual C++. A network connection is required only for missing runtimes during setup. To repair missing runtimes later, rerun setup.

For portable use, extract `dist/Bolo-windows-*.zip` and launch `Bolo.exe`. Keep the files in the extracted directory together.

On Debian or Ubuntu, install `dpkg-dev` and run the following on the distribution and architecture you want to target.

```sh
python3 scripts/package-desktop.py --installer
```

Open the generated `.deb` with your software installer or run `sudo apt install ./dist/Bolo-linux-*.deb` with the package matching your architecture. APT resolves required libraries and installs the menu entry and icon. Package installation may prompt for authentication. On other Linux distributions, install the runtime libraries using your distribution’s package manager.

For portable use, extract `dist/Bolo-linux-*.tar.gz` and run `./Bolo/Bolo`. The executable dynamically links the distribution’s libraries, including GTK 3, WebKitGTK 4.1, libcurl and ALSA. Build on the oldest distribution you intend to support. For a desktop menu entry, run the following from the extracted `Bolo` directory and ensure `~/.local/bin` is on your desktop session’s PATH.

```sh
install -Dm755 Bolo ~/.local/bin/Bolo
install -Dm644 com.anwar.Bolo.desktop ~/.local/share/applications/com.anwar.Bolo.desktop
install -Dm644 bolo.png ~/.local/share/icons/hicolor/128x128/apps/bolo.png
```

Windows and X11 support automatic paste, modifier taps, and hold-to-talk with Alt. Wayland uses the GlobalShortcuts desktop portal for a toggle chord and delivers the transcript through the clipboard. The compositor controls where the recording window appears. If the desktop lacks that portal, bind `Bolo --toggle` in its keyboard settings. The tray menu also starts and stops dictation. On desktops without a tray host, launch `Bolo --show-settings` to reopen Settings.

Both packagers enforce a 3,000,000-byte limit on all unpacked app files. Windows uses the separately installed WebView2 runtime and Linux uses system packages. User data and operating-system runtimes are outside that size.

## macOS release build

Build an optimized app for the current Mac and open it.

```sh
./scripts/build.sh
open dist/Bolo.app
```

The script packages the local window resources, fonts and app icon, then signs the bundle and runs a launch check. It reads the app version from `VERSION` and the build number from `BUILD_NUMBER`. Local builds use ad hoc signing by default. The build checks that the complete signed bundle is at most 3,000,000 bytes.

| Goal                              | Command                          | Output                                           |
| --------------------------------- | -------------------------------- | ------------------------------------------------ |
| Build for the current Mac         | `./scripts/build.sh`             | `dist/Bolo.app`                                  |
| Build and install for your user   | `./scripts/build.sh --install`   | `dist/Bolo.app` and `~/Applications/Bolo.app`    |
| Build for Apple Silicon and Intel | `./scripts/build.sh --universal` | `dist/Bolo.app` with `arm64` and `x86_64` slices |

After a universal build, verify both architectures and the signature.

```sh
lipo -archs dist/Bolo.app/Contents/MacOS/Bolo
codesign --verify --strict dist/Bolo.app
```

For a public release, follow the steps for Developer ID signing, notarization, and packaging `dist/Bolo.dmg` in the [release guide](RELEASING.md).
