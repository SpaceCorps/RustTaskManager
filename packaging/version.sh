#!/usr/bin/env bash
# Prints the tag and the commit to release, as outputs of a workflow step.
#
#   packaging/version.sh [patch|minor|major]
#
# If the version in Cargo.toml is already published, this raises that part of it
# and pushes the change. Without a part it prints nothing, so nothing is built.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

if [ "$(gh release view "v$version" --json isDraft --jq .isDraft 2>/dev/null)" = false ]; then
  old=$version
  IFS=. read -r major minor patch <<< "$old"
  case "${1:-}" in
    patch) version=$major.$minor.$((patch + 1)) ;;
    minor) version=$major.$((minor + 1)).0 ;;
    major) version=$((major + 1)).0.0 ;;
    *) echo "v$old is already published." >&2; exit 0 ;;
  esac
  sed -i "s/^version = \"$old\"/version = \"$version\"/" Cargo.toml
  cargo update --workspace --quiet
  git config user.name "github-actions[bot]"
  git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
  git commit --quiet --message "Version $version" Cargo.toml Cargo.lock
  git push --quiet origin HEAD:main
fi

echo "tag=v$version"
echo "commit=$(git rev-parse HEAD)"
