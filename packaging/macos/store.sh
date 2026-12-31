#!/bin/bash
# Build a sandboxed app for a local smoke test or a signed package for Transporter.
# This script never submits or publishes a build.
set -euo pipefail
out=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
build=${2:-1}
[[ $build =~ ^[1-9][0-9]*$ ]] || exit 2
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/RustTaskManager.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
export MACOSX_DEPLOYMENT_TARGET=11.0
target=${CARGO_TARGET_DIR:-target}
bin="$app/Contents/MacOS/rust-task-manager"
if [[ ${MAS_NATIVE_TEST:-} == 1 ]]; then
  [[ -z ${MAS_APPLICATION:-} && -z ${MAS_INSTALLER:-} && -z ${MAS_PROFILE:-} ]]
  cargo build --locked --release -p rtm-gui --features store
  cp "$target/release/rust-task-manager" "$bin"
else
  for arch in aarch64 x86_64; do
    rustup target add "$arch-apple-darwin"
    cargo build --locked --release --target "$arch-apple-darwin" -p rtm-gui --features store
  done
  lipo -create -output "$bin" "$target"/{aarch64,x86_64}-apple-darwin/release/rust-task-manager
  # The lipo of Xcode 27 takes one architecture at a time here.
  lipo "$bin" -verify_arch x86_64
  lipo "$bin" -verify_arch arm64
fi
cp assets/icon.icns "$app/Contents/Resources/icon.icns"
cp -R packaging/macos/en.lproj "$app/Contents/Resources/"
plist="$app/Contents/Info.plist"
sed "s/VERSION/$version/g" packaging/macos/Info.plist > "$plist"
plutil -replace CFBundleVersion -string "$build" "$plist"
plutil -lint "$plist" packaging/macos/store.entitlements

if [[ -z ${MAS_APPLICATION:-} && -z ${MAS_INSTALLER:-} && -z ${MAS_PROFILE:-} ]]; then
  codesign --force --sign - --entitlements packaging/macos/store.entitlements "$app"
  codesign --verify --strict "$app"
  test ! -e "$out/RustTaskManager.app"
  mv "$app" "$out/"
  echo "Local sandbox test only. No distribution signatures or upload."
  exit 0
fi
: "${MAS_APPLICATION:?Mac App Store application signing identity required}"
: "${MAS_INSTALLER:?Mac App Store installer signing identity required}"
: "${MAS_PROFILE:?Mac App Store provisioning profile required}"
[[ $MAS_APPLICATION != "Developer ID"* && $MAS_INSTALLER != "Developer ID"* ]]
security cms -D -i "$MAS_PROFILE" > "$work/profile.plist"
team=$(plutil -extract TeamIdentifier.0 raw "$work/profile.plist")
bundle=$(plutil -extract CFBundleIdentifier raw "$plist")
identifier=$(/usr/libexec/PlistBuddy -c 'Print :Entitlements:com.apple.application-identifier' "$work/profile.plist")
[[ "$identifier" == *."$bundle" ]] || { echo "Provisioning profile does not match $bundle" >&2; exit 1; }
cp "$MAS_PROFILE" "$app/Contents/embedded.provisionprofile"
cp packaging/macos/store.entitlements "$work/store.plist"
/usr/libexec/PlistBuddy -c "Add :com.apple.application-identifier string $identifier" "$work/store.plist"
/usr/libexec/PlistBuddy -c "Add :com.apple.developer.team-identifier string $team" "$work/store.plist"
codesign --force --sign "$MAS_APPLICATION" --entitlements "$work/store.plist" "$app"
codesign --verify --strict --verbose=2 "$app"
pkg="$out/RustTaskManager-store-$version-$build.pkg"
productbuild --component "$app" /Applications --sign "$MAS_INSTALLER" "$pkg"
pkgutil --check-signature "$pkg"
echo "Validate $pkg in Transporter before delivery."
