#!/bin/bash
# Builds the app for Apple silicon and Intel, and packs it as a DMG and a PKG.
#
#   packaging/macos/build.sh <output folder>
#
# Without the variables below the app is only signed for this computer, and
# other Macs warn about it. Everyone else needs an Apple Developer account:
#   APP_IDENTITY        "Developer ID Application: Name (TEAM)"
#   INSTALLER_IDENTITY  "Developer ID Installer: Name (TEAM)"
#   NOTARY_PROFILE      a profile saved with `xcrun notarytool store-credentials`
#   NOTARY_KEYCHAIN     the keychain with that profile, if it is not the usual one
set -euo pipefail

out=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
name=RustTaskManager
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

export MACOSX_DEPLOYMENT_TARGET=11.0
for arch in aarch64 x86_64; do
  rustup target add "$arch-apple-darwin"
  cargo build --locked --release --target "$arch-apple-darwin" -p rtm-gui -p rtm-cli
done

app="$work/root/Applications/$name.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/root/usr/local/bin"
for program in rust-task-manager rtm; do
  lipo -create -output "$app/Contents/MacOS/$program" \
    "target/aarch64-apple-darwin/release/$program" \
    "target/x86_64-apple-darwin/release/$program"
done
cp assets/icon.icns "$app/Contents/Resources/icon.icns"
cp -R packaging/macos/en.lproj "$app/Contents/Resources/"
sed "s/VERSION/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"

# "-" signs without an identity. Apple silicon runs nothing unsigned.
identity=${APP_IDENTITY:--}
sign=(codesign --force --options runtime --sign "$identity")
[ "$identity" = - ] || sign+=(--timestamp)
"${sign[@]}" "$app/Contents/MacOS/rtm"
"${sign[@]}" "$app"
codesign --verify --strict --verbose=2 "$app"

# Apple checks a file in minutes, or in days for a new account. So this waits
# only a while. The files are the same afterwards: once Apple accepts them, Macs
# find that out online, and `stapler` only saves them the question.
notary() {
  local command=$1; shift
  xcrun notarytool "$command" "$@" --keychain-profile "$NOTARY_PROFILE" \
    ${NOTARY_KEYCHAIN:+--keychain "$NOTARY_KEYCHAIN"}
}
checked=true
notarize() {
  local id status
  id=$(notary submit "$1" --output-format json | plutil -extract id raw -o - -)
  echo "Apple checks ${1##*/} as $id"
  notary wait "$id" --timeout 15m || true
  status=$(notary info "$id" --output-format json | plutil -extract status raw -o - -)
  echo "status: $status"
  case $status in
    Accepted) xcrun stapler staple "$1" ;;
    "In Progress")
      checked=false
      echo "::warning title=macOS::Apple still checks ${1##*/} ($id)." ;;
    *) notary log "$id"; exit 1 ;;
  esac
}

mkdir "$work/dmg"
cp -R "$app" "$work/dmg/"
ln -s /Applications "$work/dmg/Applications"
dmg="$out/$name-macos.dmg"
hdiutil create -volname "$name" -srcfolder "$work/dmg" -format UDZO -ov "$dmg"
[ "$identity" = - ] || codesign --sign "$identity" --timestamp "$dmg"
[ -z "${NOTARY_PROFILE:-}" ] || notarize "$dmg"

# The package also puts `rtm` on the PATH. The app must stay in /Applications,
# because the link points there.
ln -s "/Applications/$name.app/Contents/MacOS/rtm" "$work/root/usr/local/bin/rtm"
pkgbuild --analyze --root "$work/root" "$work/parts.plist"
plutil -replace 0.BundleIsRelocatable -bool NO "$work/parts.plist"
pkgbuild --root "$work/root" --component-plist "$work/parts.plist" \
  --identifier com.spacecorpstechnology.rust-task-manager --version "$version" \
  --install-location / "$work/part.pkg"
pkg="$out/$name-macos.pkg"
product=(productbuild --package "$work/part.pkg")
[ -z "${INSTALLER_IDENTITY:-}" ] || product+=(--sign "$INSTALLER_IDENTITY" --timestamp)
"${product[@]}" "$pkg"
[ -z "${NOTARY_PROFILE:-}" ] || notarize "$pkg"

[ -n "${NOTARY_PROFILE:-}" ] || checked=false
echo "checked=$checked" >> "${GITHUB_OUTPUT:-/dev/null}"
