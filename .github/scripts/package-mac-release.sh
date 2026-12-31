#!/usr/bin/env bash
set -euo pipefail
out=dist/release
mkdir -p "$out"
notarize() {
  xcrun notarytool submit "$1" --keychain-profile bolo-release --keychain "$BOLO_SIGNING_KEYCHAIN" --wait
  xcrun stapler staple "$2"
  xcrun stapler validate "$2"
}

case "$CHANNEL" in
  beta)
    printf '%s\n' "$GITHUB_RUN_NUMBER" > BUILD_NUMBER
    export BOLO_SIGNING_IDENTITY=-
    mode=(--preview)
    ;;
  stable)
    if [[ $TAG == v1.0.0 || $TAG == v2.0.0 ]]; then
      export BOLO_SIGNING_IDENTITY=-
      mode=(--ad-hoc)
    else
      : "${BOLO_SIGNING_IDENTITY:?Missing stable signing identity}"
      [[ $BOLO_SIGNING_IDENTITY != '-' ]]
      mode=(--unnotarized)
    fi
    ;;
  *) exit 2 ;;
esac

./scripts/build.sh --universal
app=dist/Bolo.app
zip="$out/Bolo-macos-universal.zip"
dmg="$out/Bolo.dmg"
python="$RUNNER_TEMP/dmg-tools/bin/python"
if [[ ${BOLO_NOTARIZE:-0} == 1 ]]; then
  ditto -c -k --keepParent "$app" "$RUNNER_TEMP/notary-app.zip"
  notarize "$RUNNER_TEMP/notary-app.zip" "$app"
  "$python" scripts/package-dmg.py --output "$dmg"
else
  "$python" scripts/package-dmg.py "${mode[@]}" --output "$dmg"
fi
if [[ $CHANNEL == stable ]]; then
  timestamp=--timestamp
  if [[ $BOLO_SIGNING_IDENTITY == - ]]; then timestamp=--timestamp=none; fi
  codesign --force --sign "$BOLO_SIGNING_IDENTITY" "$timestamp" "$dmg"
  cp docs/media/Bolo-Promo.mp4 "$out/"
fi
if [[ ${BOLO_NOTARIZE:-0} == 1 ]]; then
  notarize "$dmg" "$dmg"
  spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
fi
if [[ $CHANNEL == stable ]]; then codesign --verify --strict "$dmg"; fi
hdiutil verify "$dmg"
ditto -c -k --keepParent "$app" "$zip"
check=$(mktemp -d "$RUNNER_TEMP/bolo-launch.XXXXXX")
ditto -x -k "$zip" "$check"
codesign --verify --strict --all-architectures "$check/Bolo.app"
for arch in arm64 x86_64; do
  lipo "$check/Bolo.app/Contents/MacOS/Bolo" -verify_arch "$arch"
done
"$python" - "$check/Bolo.app" "$dmg" <<'PYTHON'
import hashlib, json, pathlib, subprocess, sys
app, dmg = map(pathlib.Path, sys.argv[1:])
exe = app / 'Contents/MacOS/Bolo'
size = sum(p.stat().st_size for p in app.rglob('*') if p.is_file())
if size > 3_000_000:
    sys.exit(f'Final app exceeds 3 MB: {size:,} bytes')
diagnostics = json.loads(subprocess.check_output([exe, '--diagnose'], timeout=15))
assert diagnostics['appVersion'] == pathlib.Path('VERSION').read_text().strip()
assert diagnostics['bundledFonts'] and all(diagnostics['bundledFonts'].values())
report = dmg.with_suffix('.json')
data = json.loads(report.read_text())
data['sha256'] = hashlib.sha256(dmg.read_bytes()).hexdigest()
report.write_text(json.dumps(data, indent=2) + '\n')
PYTHON
