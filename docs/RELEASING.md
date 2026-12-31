# Releasing Bolo

## GitHub Actions

The **Release Bolo** workflow publishes a universal macOS DMG and ZIP, a Windows x86-64 setup EXE and ZIP, and Linux amd64 and arm64 Debian packages and portable archives. It runs the native tests and packaged-app checks before publishing. Each platform retains its 3,000,000-byte unpacked app limit. The Mac installer also includes Finder artwork.

**Stable releases.** Set the same version in `VERSION` and `Cargo.toml`, update `Cargo.lock`, and increment `BUILD_NUMBER`. Commit those changes with the source you want to ship. Push the matching tag from that commit.

```sh
tag="v$(cat VERSION)"
git tag "$tag"
git push origin "$tag"
```

You can also use **Actions → Release Bolo → Run workflow**. An existing tag selects that tag’s commit. For a new tag, the workflow uses the selected revision and verifies the version before creating the tag. The optional `version` input accepts a stable tag such as `v0.1.4`. A blank input uses the selected revision’s `VERSION`.

Versions 1.0.0 and 2.0.0 use ad hoc signing for macOS and are unnotarized. Later stable versions need the signing secrets below. Ordinary pushes to main do not publish a release.

**Beta releases.** Each push to `beta` produces a prerelease tagged `beta-<run number>-<short SHA>`. The Mac beta uses an ad hoc signature and the workflow run number as its bundle build number. The latest stable download continues to point to the stable release.

**Signing configuration.** Set the following repository Actions secrets for stable Mac releases. Beta builds use no signing secrets.

| Secret | Value |
| --- | --- |
| `BOLO_SIGNING_P12_BASE64` | Base64-encoded P12 containing the signing certificate and private key |
| `BOLO_SIGNING_P12_PASSWORD` | Password for that P12 |
| `BOLO_NOTARY_KEY_P8_BASE64` | Base64-encoded App Store Connect team API private key for notarization |
| `BOLO_NOTARY_KEY_ID` | API key ID |
| `BOLO_NOTARY_ISSUER_ID` | Team API issuer ID |

The first two secrets are required for stable releases. Use a Developer ID Application certificate and set all three notary secrets for Apple notarization. The workflow submits and staples both the app and the finished DMG. With signing credentials alone, it follows Bolo’s certificate-signed, unnotarized packaging mode and discloses that status in the release notes. The Bolo Windows setup EXE and application are unsigned. Setup verifies the Microsoft signatures on runtime downloads.

GitHub publishes the draft once all expected files and SHA-256 checksums are present. A failed upload can be retried from the original run. A retry checks the tag’s commit and leaves an already-published release intact. Stable releases include generated notes, the Mac verification report and the promo video. Users can verify the downloads with the attached `SHA256SUMS-*.txt`.

## Local macOS packaging

## Build

1. Update the version files and increase `BUILD_NUMBER`.
2. Run `cargo test --locked`.
3. Set `BOLO_SIGNING_IDENTITY` to the intended signing identity.
4. Run `./scripts/build.sh --universal`.

The result is `dist/Bolo.app`, with Apple Silicon and Intel executable slices.
The build enables the hardened runtime for certificate-signed builds and includes the microphone entitlement.
It keeps the original bundle identifier for existing settings.

## Apple validation

For the Developer ID distribution workflow, submit the signed app to Apple with your configured credentials.
After an **Accepted** result, staple the ticket and check it:

```sh
xcrun stapler staple "dist/Bolo.app"
xcrun stapler validate "dist/Bolo.app"
spctl --assess --type execute --verbose=2 "dist/Bolo.app"
```

## Package the installer

Use a separate Python environment for packaging:

```sh
python3 -m venv .local/release-tools
.local/release-tools/bin/pip install 'dmgbuild[badge-icons]==1.6.7'
.local/release-tools/bin/python scripts/package-dmg.py
```

The script requires a valid Developer ID signature, a stapled ticket and a passing Gatekeeper assessment.
It creates the themed Finder disk image with an Applications link.
It mounts the result and checks every architecture signature and executable before marking the package ready.
Do not add Finder metadata to the app after signing. In particular, hiding its filename extension can invalidate strict signature checks.
`--preview` permits a local installer preview.

Sign the DMG with Developer ID, submit it for notarization, and staple the accepted ticket.
Run `xcrun stapler validate dist/Bolo.dmg` before release.
Check it with `hdiutil verify` and `spctl --assess --type open --context context:primary-signature --verbose=2`.

## Check the download experience

- Mount the final DMG and inspect its icon layout and instruction text.
- Copy the app to Applications. Eject the DMG before launching the installed copy.
- Test onboarding, sign-in, permissions, a recording, paste and cancel.
- Check light and dark mode and Reduce Motion.
- Download the uploaded asset through its public release URL and compare its SHA-256 checksum.
- Check Gatekeeper with quarantine on the downloaded copy. Do not disable security checks.
- Prefer a separate Mac with no earlier Bolo grants for a final first-install check.

An Intel slice can be built on Apple Silicon, but Intel execution requires a separate check.

## Publish

Attach `Bolo.dmg`, an app ZIP, checksums, release notes and the promo MP4 to the matching GitHub release.
The website's download link must point to the uploaded release asset.
Update the README, website and launch drafts to the same version and verified release status.
Keep signing keys, credentials and local capture logs out of Git.

## Packaging modes

For the v0.1.4 packaging workflow, run `scripts/package-dmg.py --unnotarized`.
This mode requires a certificate signature and preserves the actual validation results in the JSON report.
The default mode requires Developer ID signing, a stapled ticket, and a passing system assessment.
Keep the package report accurate for the selected mode.
