#!/usr/bin/env bash
# Copies the cask into a clone of a Homebrew tap, and pushes it if it changed.
#
#   packaging/tap.sh <folder with Casks> <clone> <message>
set -euo pipefail

mkdir -p "$2/Casks"
cp "$1"/Casks/* "$2/Casks/"
cd "$2"
git add Casks
git diff --cached --quiet && exit 0
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
git commit --message "$3"
git push origin HEAD
