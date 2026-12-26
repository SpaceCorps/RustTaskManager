#!/bin/bash
# Packs the programs for this computer's CPU as a .deb and a .tar.gz.
#
#   packaging/linux/build.sh <output folder>
set -euo pipefail

out=$(mkdir -p "$1" && cd "$1" && pwd)
cd "$(dirname "$0")/../.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
arch=$(dpkg --print-architecture)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cargo build --locked --release -p rtm-gui -p rtm-cli
install -Dm755 -t "$work/usr/bin" target/release/rust-task-manager target/release/rtm
install -Dm644 -t "$work/usr/share/applications" packaging/linux/rust-task-manager.desktop
install -Dm644 assets/icon.png "$work/usr/share/icons/hicolor/512x512/apps/rust-task-manager.png"
install -Dm644 LICENSE "$work/usr/share/doc/rust-task-manager/copyright"
tar -C "$work" --owner=0 --group=0 -czf "$out/RustTaskManager-$version-linux-$arch.tar.gz" usr

mkdir "$work/DEBIAN"
cat > "$work/DEBIAN/control" <<EOF
Package: rust-task-manager
Version: $version
Architecture: $arch
Maintainer: SpaceCorps Technology <noreply@spacecorpstechnology.com>
Section: utils
Priority: optional
Depends: libc6, libgl1, libxkbcommon0
Recommends: libxkbcommon-x11-0, libwayland-client0
Description: Task manager with history, ports and a process tree
EOF
dpkg-deb --root-owner-group --build "$work" "$out/RustTaskManager-$version-linux-$arch.deb"
