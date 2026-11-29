#!/usr/bin/env bash
set -euo pipefail
repo=$GITHUB_REPOSITORY
cd packages
assets=(Bolo.dmg Bolo-macos-universal.zip Bolo-Setup-x86_64.exe Bolo-linux-amd64.deb Bolo-linux-arm64.deb Bolo-windows-x86_64.zip Bolo-linux-x86_64.tar.gz Bolo-linux-aarch64.tar.gz Bolo.json)
case "$CHANNEL" in
  beta)
    title="Bolo Beta $GITHUB_RUN_NUMBER"
    flags=(--prerelease --latest=false)
    ;;
  stable)
    title="Bolo ${TAG#v}"
    flags=(--prerelease=false)
    assets+=(Bolo-Promo.mp4)
    ;;
  *) exit 2 ;;
esac
for asset in "${assets[@]}"; do
  [[ -s $asset ]] || { echo "Missing release asset: $asset" >&2; exit 1; }
done
jq -er '.sha256 + "  Bolo.dmg"' Bolo.json | sha256sum -c -
sums="SHA256SUMS-${TAG#v}.txt"
sha256sum "${assets[@]}" > "$sums"
sha256sum -c "$sums"
assets+=("$sums")

# Create a missing tag at the exact tested commit. Never move an existing tag.
ref="refs/tags/$TAG"
if git ls-remote --exit-code origin "$ref" >/dev/null; then
  git fetch --no-tags origin "$ref"
  [[ $(git rev-parse 'FETCH_HEAD^{commit}') == "$RELEASE_SHA" ]] || { echo "$TAG points to a different commit" >&2; exit 1; }
else
  status=$?
  [[ $status == 2 ]] || exit "$status"
  gh api --method POST "repos/$repo/git/refs" -f ref="$ref" -f sha="$RELEASE_SHA" >/dev/null
fi

notes="$RUNNER_TEMP/bolo-notes.md"
cat > "$notes" <<'NOTES'
### Downloads

- **macOS 13+** — open `Bolo.dmg` and drag Bolo to Applications. The installer and Mac ZIP support Intel and Apple Silicon.
- **Windows x86-64** — open `Bolo-Setup-x86_64.exe` and click Install. Setup lists and installs any missing Microsoft Visual C++ and WebView2 runtimes.
- **Ubuntu / Debian** — open the `.deb` for your processor (amd64 or arm64) in your package installer and click Install to install Bolo and its dependencies. The Linux tarballs and Windows ZIP are also available for portable use.

NOTES
if [[ $CHANNEL == beta ]]; then
  echo "Beta build from commit $RELEASE_SHA. The Mac app uses an ad hoc signature." >> "$notes"
elif jq -e '.ad_hoc' Bolo.json >/dev/null; then
  echo 'The macOS app and disk image are ad hoc signed and unnotarized.' >> "$notes"
elif jq -e '.notarized_app_verified' Bolo.json >/dev/null; then
  echo 'Apple notarization was verified for the Mac app and installer.' >> "$notes"
else
  echo 'The Mac app and installer are certificate-signed and unnotarized.' >> "$notes"
fi

if draft=$(gh release view "$TAG" --repo "$repo" --json isDraft --jq .isDraft); then
  if [[ $draft == false ]]; then
    echo "$TAG is already published."
    exit 0
  fi
fi
if [[ $CHANNEL == stable ]]; then
  printf '\n' >> "$notes"
  gh api --method POST "repos/$repo/releases/generate-notes" -f tag_name="$TAG" -f target_commitish="$RELEASE_SHA" --jq .body >> "$notes"
fi
if [[ ${draft:-} != true ]]; then
  gh release create "$TAG" --repo "$repo" --verify-tag --target "$RELEASE_SHA" --title "$title" \
    --draft "${flags[@]}" --notes-file "$notes"
fi
gh release upload "$TAG" --repo "$repo" "${assets[@]}" --clobber
gh release edit "$TAG" --repo "$repo" --draft=false --title "$title" --notes-file "$notes" "${flags[@]}"
