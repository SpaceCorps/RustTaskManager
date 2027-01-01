#!/usr/bin/env bash
# Prints the start of the release notes: which file is for which computer.
#
# MACOS says what to write about macOS: "later" when its files are not there
# yet, "checked" when Apple has checked them, or anything else.
set -euo pipefail

macos="\`RustTaskManager-macos.dmg\`, for Apple silicon and Intel."
case "${MACOS:-}" in
  later) macos="the files follow here as soon as they are built." ;;
  checked) ;;
  *) macos+=" Apple has not checked the app yet, so macOS can block the first start. Allow it under **System Settings > Privacy & Security**." ;;
esac

cat <<EOF
**Windows updates** — If you have 0.1.0, close Rust Task Manager and run the matching setup once. Starting with 0.1.1, the app checks GitHub daily for new releases. Use **Settings → About** to check now or turn daily checks off.

- **Windows:** \`RustTaskManager-windows-x64-setup.exe\` for Intel and AMD, \`RustTaskManager-windows-arm64-setup.exe\` for Arm. The installer is unsigned. Verify its SHA-256 against \`SHA256SUMS\` before running it.
- **macOS:** $macos
- **Linux:** \`.deb\` or \`.tar.gz\`, \`amd64\` for Intel and AMD, \`arm64\` for Arm.

\`SHA256SUMS\` has the checksums. The files \`.msixupload\`, \`winget-manifests.tar.gz\` and \`rust-task-manager.rb\` are for the Microsoft Store and for package managers.
EOF
