#!/bin/bash
# Puts the Apple certificates into a keychain of its own, and prints the
# variables for build.sh. For the release build on GitHub, which passes:
#   APPLE_CERTIFICATES           a .p12 file with both certificates, in base64
#   APPLE_CERTIFICATES_PASSWORD  the password of that file
#   APPLE_ID, APPLE_TEAM_ID, APPLE_APP_PASSWORD  for the notary service
set -euo pipefail

keychain="$RUNNER_TEMP/release.keychain-db"
file="$RUNNER_TEMP/certificates.p12"
password=$(uuidgen)
trap 'rm -f "$file"' EXIT
base64 --decode <<< "$APPLE_CERTIFICATES" > "$file"
{
  security create-keychain -p "$password" "$keychain"
  security set-keychain-settings -lut 7200 "$keychain"
  security unlock-keychain -p "$password" "$keychain"
  security import "$file" -k "$keychain" -P "$APPLE_CERTIFICATES_PASSWORD" \
    -T /usr/bin/codesign -T /usr/bin/productbuild
  security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain"
  security list-keychains -d user -s "$keychain" login.keychain-db
  xcrun notarytool store-credentials rtm --keychain "$keychain" \
    --apple-id "$APPLE_ID" --team-id "$APPLE_TEAM_ID" --password "$APPLE_APP_PASSWORD"
} >&2

identity() {
  security find-identity -v "$keychain" | sed -n "s/.*\"\($1: .*\)\"/\1/p" | head -1
}
echo "APP_IDENTITY=$(identity 'Developer ID Application')"
echo "INSTALLER_IDENTITY=$(identity 'Developer ID Installer')"
echo "NOTARY_PROFILE=rtm"
echo "NOTARY_KEYCHAIN=$keychain"
