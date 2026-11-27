# Build Bolo on macOS

Run the commands below from the repository root, where `Package.swift` lives. Use macOS 13 or later, Xcode Command Line Tools with Swift 5.9 or later, and Python 3.

## Development build

Build the debug executable and run the tests after a code change.

```sh
swift build -c debug
swift test
```

To launch the debug build with Settings open, first quit any running copy of Bolo from its menu bar icon so it releases the global shortcut. Then start the app.

```sh
swift run -c debug Bolo --show-settings
```

Use SwiftPM’s build path to run diagnostics without opening a window.

```sh
debug_dir="$(swift build -c debug --show-bin-path)"
"$debug_dir/Bolo" --diagnose
```

For end-to-end testing of microphone permission, Accessibility, and automatic paste, use the app bundle below. macOS can assign a different permission context to an executable launched from Terminal.

## Release build

Build an optimized app for the current Mac and open it.

```sh
./scripts/build.sh
open dist/Bolo.app
```

The script packages the fonts, voice helpers, and app icon, then signs the bundle and runs a launch check. It reads the app version from `VERSION` and the build number from `BUILD_NUMBER`. Local builds use ad hoc signing by default.

| Goal | Command | Output |
| --- | --- | --- |
| Build for the current Mac | `./scripts/build.sh` | `dist/Bolo.app` |
| Build and install for your user | `./scripts/build.sh --install` | `dist/Bolo.app` and `~/Applications/Bolo.app` |
| Build for Apple Silicon and Intel | `./scripts/build.sh --universal` | `dist/Bolo.app` with `arm64` and `x86_64` slices |

After a universal build, verify both architectures and the signature.

```sh
lipo -archs dist/Bolo.app/Contents/MacOS/Bolo
codesign --verify --strict dist/Bolo.app
```

For a public release, follow the steps for Developer ID signing, notarization, and packaging `dist/Bolo.dmg` in the [release guide](RELEASING.md).
