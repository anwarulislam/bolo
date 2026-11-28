# Build Bolo on macOS

Run the commands below from the repository root, on macOS 13 or later with stable Rust, Xcode Command Line Tools and Python 3.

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

## Release build

Build an optimized app for the current Mac and open it.

```sh
./scripts/build.sh
open dist/Bolo.app
```

The script packages the local window resources, fonts and app icon, then signs the bundle and runs a launch check. It reads the app version from `VERSION` and the build number from `BUILD_NUMBER`. Local builds use ad hoc signing by default. The build checks that the complete signed bundle is at most 3,000,000 bytes.

| Goal | Command | Output |
| --- | --- | --- |
| Build for the current Mac | `./scripts/build.sh` | `dist/Bolo.app` |
| Build and install for your user | `./scripts/build.sh --install` | `dist/Bolo.app` and `~/Applications/Bolo.app` |
| Build for Apple Silicon and Intel | `./scripts/build.sh --universal` | `dist/Bolo.app` with `arm64` and `x86_64` slices |

Install both Rust targets with `rustup target add aarch64-apple-darwin x86_64-apple-darwin` before building a universal app. After a universal build, verify both architectures and the signature.

```sh
lipo -archs dist/Bolo.app/Contents/MacOS/Bolo
codesign --verify --strict dist/Bolo.app
```

For a public release, follow the steps for Developer ID signing, notarization, and packaging `dist/Bolo.dmg` in the [release guide](RELEASING.md).
