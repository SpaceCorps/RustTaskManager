#!/usr/bin/env bash
# Detached signatures for the website installers. Does not sign or change MSIX.
set -euo pipefail
if [[ -z ${RTM_UPDATE_PUBLIC_KEY:-} && -z ${RTM_UPDATE_PRIVATE_KEY:-} ]]; then
  echo "No update key configured. Website builds will link to GitHub."
  exit 0
fi
: "${RTM_UPDATE_PRIVATE_KEY:?Missing private key}"
: "${RTM_UPDATE_PUBLIC_KEY:?Missing public key}"
[[ $1 =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
umask 077
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
printf '%s\n' "$RTM_UPDATE_PRIVATE_KEY" > "$work/key.pem"
unset RTM_UPDATE_PRIVATE_KEY
openssl pkey -in "$work/key.pem" -pubout -outform DER -out "$work/key.der"
# Ed25519 SubjectPublicKeyInfo header, followed by the pinned public key.
actual=$(od -An -tx1 -v "$work/key.der" | tr -d ' \n')
[[ "$actual" == "302a300506032b6570032100$RTM_UPDATE_PUBLIC_KEY" ]] || {
  echo "The update signing keys do not match." >&2
  exit 1
}
for arch in x64 arm64; do
  name=RustTaskManager-windows-$arch-setup.exe
  hash=$(sha256sum "$2/$name" | cut -d' ' -f1)
  printf '%s/%s\n%s\n' "$1" "$name" "$hash" > "$work/message"
  openssl pkeyutl -sign -inkey "$work/key.pem" -rawin -in "$work/message" -out "$2/$name.sig"
  openssl pkeyutl -verify -pubin -inkey "$work/key.der" -keyform DER -rawin \
    -in "$work/message" -sigfile "$2/$name.sig"
done
