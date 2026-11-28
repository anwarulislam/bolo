#!/usr/bin/env bash
set -euo pipefail
: "${CERTIFICATE:?Set BOLO_SIGNING_P12_BASE64}" "${PASSWORD:?Set BOLO_SIGNING_P12_PASSWORD}"
umask 077
keychain="$RUNNER_TEMP/bolo-signing.keychain-db"
password=$(openssl rand -hex 24)
p12=$(mktemp "$RUNNER_TEMP/bolo-identity.XXXXXX")
pem=$(mktemp "$RUNNER_TEMP/bolo-certificate.XXXXXX")
trap 'rm -f "$p12" "$pem"' EXIT
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 21600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security list-keychains -d user -s "$keychain" "$HOME/Library/Keychains/login.keychain-db"
printf '%s' "$CERTIFICATE" | base64 -D > "$p12"
security import "$p12" -k "$keychain" -P "$PASSWORD" -T /usr/bin/codesign
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null

# A dedicated self-signed identity is supported for certificate-signed, unnotarized releases.
security find-certificate -p "$keychain" > "$pem"
if openssl verify -check_ss_sig -CAfile "$pem" "$pem" >/dev/null 2>&1; then
  sudo security add-trusted-cert -d -r trustRoot -p codeSign -k /Library/Keychains/System.keychain "$pem"
fi
identity=$(security find-identity -v -p codesigning "$keychain" | awk '/1\) / {print $2}')
[[ $identity =~ ^[A-Fa-f0-9]{40}$ ]] || { echo "No usable code-signing identity in the P12" >&2; exit 1; }
printf 'BOLO_SIGNING_IDENTITY=%s\nBOLO_SIGNING_KEYCHAIN=%s\n' "$identity" "$keychain" >> "$GITHUB_ENV"
