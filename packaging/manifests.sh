#!/bin/bash
# Writes the winget manifests or the Homebrew cask for a release, whichever the
# installers in the folder are for.
#
#   packaging/manifests.sh <owner/repository> <folder with the installers> <output folder>
#
# MACOS_CHECKED=true leaves out the warning about an app that Apple has not checked.
set -euo pipefail

repository=$1 files=$2 out=$3
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$(dirname "$0")/../Cargo.toml" | head -1)
url="https://github.com/$repository/releases/download/v$version"
id=SpaceCorps.RustTaskManager
schema=1.12.0
hash() { sha256sum "$files/$1" | cut -d' ' -f1; }

if [ -e "$files/RustTaskManager-windows-x64-setup.exe" ]; then

# The folder has the layout of github.com/microsoft/winget-pkgs.
winget="$out/winget/manifests/s/SpaceCorps/RustTaskManager/$version"
mkdir -p "$winget"

cat > "$winget/$id.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.version.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $version
DefaultLocale: en-US
ManifestType: version
ManifestVersion: $schema
EOF

x64=RustTaskManager-windows-x64-setup.exe
arm64=RustTaskManager-windows-arm64-setup.exe
cat > "$winget/$id.installer.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.installer.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $version
MinimumOSVersion: 10.0.17763.0
InstallerType: nullsoft
Scope: user
UpgradeBehavior: install
Commands:
- rtm
Installers:
- Architecture: x64
  InstallerUrl: $url/$x64
  InstallerSha256: $(hash "$x64" | tr a-f A-F)
- Architecture: arm64
  InstallerUrl: $url/$arm64
  InstallerSha256: $(hash "$arm64" | tr a-f A-F)
ManifestType: installer
ManifestVersion: $schema
EOF

cat > "$winget/$id.locale.en-US.yaml" <<EOF
# yaml-language-server: \$schema=https://aka.ms/winget-manifest.defaultLocale.$schema.schema.json
PackageIdentifier: $id
PackageVersion: $version
PackageLocale: en-US
Publisher: SpaceCorps Technology
PublisherUrl: https://github.com/${repository%/*}
PackageName: Rust Task Manager
PackageUrl: https://github.com/$repository
License: MIT
LicenseUrl: https://github.com/$repository/blob/v$version/LICENSE
ShortDescription: Task manager with history, ports and a process tree
Moniker: rust-task-manager
Tags:
- process
- monitor
- task-manager
ReleaseNotesUrl: https://github.com/$repository/releases/tag/v$version
ManifestType: defaultLocale
ManifestVersion: $schema
EOF

fi
[ -e "$files/RustTaskManager-macos.dmg" ] || exit 0
mkdir -p "$out/homebrew/Casks"

# macOS blocks the first start of an app that Apple has not checked.
caveats=
if [ "${MACOS_CHECKED:-false}" != true ]; then
  caveats='
  caveats <<~TEXT
    Rust Task Manager is not notarized by Apple yet. If macOS blocks it, allow it in
    System Settings > Privacy & Security.
  TEXT
'
fi

cat > "$out/homebrew/Casks/rust-task-manager.rb" <<EOF
cask "rust-task-manager" do
  version "$version"
  sha256 "$(hash "RustTaskManager-macos.dmg")"

  url "https://github.com/$repository/releases/download/v#{version}/RustTaskManager-macos.dmg"
  name "Rust Task Manager"
  desc "Task manager with history, ports and a process tree"
  homepage "https://github.com/$repository"

  app "RustTaskManager.app"
  binary "#{appdir}/RustTaskManager.app/Contents/MacOS/rtm"

  zap trash: "~/Library/Application Support/RustTaskManager"
${caveats}end
EOF
