#!/usr/bin/env bash
# Prints the start of the release notes: which file is for which computer.
set -euo pipefail

macos=""
if [ "${MACOS_SIGNED:-}" != true ]; then
  macos=" Apple has not checked the app yet, so macOS blocks the first start. Allow it under **System Settings > Privacy & Security**."
fi

cat <<EOF
- **Windows:** \`RustTaskManager-windows-x64-setup.exe\` for Intel and AMD, \`RustTaskManager-windows-arm64-setup.exe\` for Arm. The setup is not signed, so Windows can warn. Select **More info**, then **Run anyway**.
- **macOS:** \`RustTaskManager-macos.dmg\`, for Apple silicon and Intel.$macos
- **Linux:** \`.deb\` or \`.tar.gz\`, \`amd64\` for Intel and AMD, \`arm64\` for Arm.

\`SHA256SUMS\` has the checksums. The \`.msixupload\` file and \`package-manifests.tar.gz\` are for the Microsoft Store and for package managers.
EOF
