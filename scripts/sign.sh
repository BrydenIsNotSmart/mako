#!/bin/bash
# Signs the list of a release's files with the key in $KEY: KEY="$(cat mako-update.pem)" bash scripts/sign.sh SHA256SUMS
# The desktop app has the public half, in apps/desktop/src-tauri/update.pub, so the two have to belong together.
set -euo pipefail
[ -n "${KEY:-}" ] || { echo "There is no key to sign with (the secret UPDATE_KEY)."; exit 1; }
key=$(mktemp); trap 'rm -f "$key" "$key.pub"' EXIT; printf '%s\n' "$KEY" > "$key"
openssl pkey -in "$key" -pubout -out "$key.pub"
[ "$(openssl pkey -in "$key" -pubout -outform DER | tail -c 32 | od -An -tx1 | tr -d ' \n')" = "$(tr -d ' \n' < "$(dirname "$0")/../apps/desktop/src-tauri/update.pub")" ] || { echo "That key does not belong to update.pub."; exit 1; }
openssl pkeyutl -sign -rawin -inkey "$key" -in "$1" -out "$1.raw"
openssl pkeyutl -verify -rawin -pubin -inkey "$key.pub" -in "$1" -sigfile "$1.raw"
od -An -tx1 -v "$1.raw" | tr -d ' \n' > "$1.sig"; rm "$1.raw"
