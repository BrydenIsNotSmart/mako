#!/bin/bash
# Builds Mako release artifacts locally (Linux, Arch, Android, Roku, TV) and optionally publishes a GitHub Release + Docker image,
# without waiting on GitHub Actions. Windows (.exe) and macOS (.dmg) installers can be dropped in via --extra DIR before publishing.
#
# Usage:
#   bash scripts/release.sh [--targets linux,arch,android,roku,tv] [--extra DIR] [--publish] [--with-docker]
#
# Environment variables (when needed):
#   ANDROID_KEYSTORE_FILE=/path/to/key.p12  (or base64 ANDROID_KEYSTORE)
#   ANDROID_KEYSTORE_PASSWORD=...
#   UPDATE_KEY_FILE=/path/to/mako-update.pem (or UPDATE_KEY)
set -euo pipefail

TARGETS="linux,arch,android,roku,tv"
EXTRA_DIR=""
PUBLISH=0
WITH_DOCKER=0

while [ $# -gt 0 ]; do
  case "$1" in
    --targets) TARGETS="$2"; shift 2 ;;
    --extra) EXTRA_DIR="$2"; shift 2 ;;
    --publish) PUBLISH=1; shift ;;
    --with-docker) WITH_DOCKER=1; shift ;;
    -h|--help)
      sed -n '2,12p' "$0"
      exit 0
      ;;
    *) echo "Unknown argument: $1" >&2; exit 1 ;;
  esac
done

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
V="$(node "$ROOT/scripts/version.mjs")"
OUT="$ROOT/release/v$V"
mkdir -p "$OUT"

if ! grep -q "^## $V\b" "$ROOT/CHANGELOG.md"; then
  echo "CHANGELOG.md says nothing about $V." >&2
  exit 1
fi

want() { [[ ",$TARGETS," == *",$1,"* ]]; }

build_linux() {
  echo "==> Building Linux desktop (.deb, .rpm) in ubuntu:24.04 container..."
  docker run --rm \
    -e "HOST_UID=$(id -u)" \
    -e "HOST_GID=$(id -g)" \
    -v "$ROOT:/src:ro" \
    -v "$OUT:/out" \
    -v mako-cargo-cache:/root/.cargo/registry \
    -v mako-cargo-git:/root/.cargo/git \
    -v mako-pnpm-store:/root/.local/share/pnpm/store \
    -v mako-linux-target:/work/apps/desktop/src-tauri/target \
    ubuntu:24.04 bash -euo pipefail -c '
      export DEBIAN_FRONTEND=noninteractive
      apt-get update
      apt-get install -y --no-install-recommends ca-certificates curl build-essential pkg-config libssl-dev libwebkit2gtk-4.1-dev libgtk-3-dev rpm
      curl -fsSL https://deb.nodesource.com/setup_24.x | bash -
      apt-get install -y --no-install-recommends nodejs
      npm install -g pnpm@12.29.0
      curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
      export PATH="/root/.cargo/bin:$PATH"
      mkdir -p /work
      tar -C /src --exclude=.git --exclude=node_modules --exclude=release --exclude=target -cf - . | tar -C /work -xf -
      cd /work
      pnpm install --frozen-lockfile --filter "@mako/desktop..."
      cd apps/desktop
      pnpm check && pnpm ui
      cargo test --locked --manifest-path src-tauri/Cargo.toml
      pnpm tauri build
      cp src-tauri/target/release/bundle/deb/*.deb /out/
      cp src-tauri/target/release/bundle/rpm/*.rpm /out/
      chown "$HOST_UID:$HOST_GID" /out/*.deb /out/*.rpm
    '
}

build_arch() {
  echo "==> Building Arch package (.pkg.tar.zst)..."
  local deb
  deb="$(find "$OUT" -maxdepth 1 -name '*.deb' | head -1)"
  if [ -z "$deb" ]; then
    echo "No .deb found in $OUT. Run with linux target first." >&2
    exit 1
  fi
  local work
  work="$(mktemp -d "${TMPDIR:-/tmp}/mako-arch-$V.XXXXXX")"
  trap 'rm -rf "$work"' RETURN
  mkdir -p "$work/src-tauri/target/release/bundle/deb/Mako_${V}_amd64"
  (cd "$work/src-tauri/target/release/bundle/deb/Mako_${V}_amd64" && ar x "$deb")
  cp -a "$ROOT/apps/desktop/arch" "$work/arch"
  (cd "$work/arch" && makepkg -f --nodeps)
  cp "$work"/arch/*.pkg.tar.zst "$OUT/"
}

build_android() {
  echo "==> Building signed Android APK..."
  if [ -z "${ANDROID_KEYSTORE_FILE:-}" ] && [ -z "${ANDROID_KEYSTORE:-}" ]; then
    echo "Set ANDROID_KEYSTORE_FILE (path to .p12) or ANDROID_KEYSTORE (base64) and ANDROID_KEYSTORE_PASSWORD." >&2
    exit 1
  fi
  : "${ANDROID_KEYSTORE_PASSWORD:?Set ANDROID_KEYSTORE_PASSWORD}"

  local keyfile="" tmpkey=""
  if [ -n "${ANDROID_KEYSTORE_FILE:-}" ]; then
    keyfile="$ANDROID_KEYSTORE_FILE"
  else
    tmpkey="$(mktemp "${TMPDIR:-/tmp}/mako-key.XXXXXX.p12")"
    trap 'rm -f "$tmpkey"' RETURN
    printf '%s' "$ANDROID_KEYSTORE" | base64 -d > "$tmpkey"
    keyfile="$tmpkey"
  fi

  (
    cd "$ROOT/apps/native"
    pnpm check && pnpm run prebuild
    cd android
    ./gradlew assembleRelease --no-daemon \
      -PreactNativeArchitectures=armeabi-v7a,arm64-v8a,x86_64 \
      -Pandroid.injected.signing.store.file="$keyfile" \
      -Pandroid.injected.signing.store.password="$ANDROID_KEYSTORE_PASSWORD" \
      -Pandroid.injected.signing.key.alias=mako \
      -Pandroid.injected.signing.key.password="$ANDROID_KEYSTORE_PASSWORD"
    local apk="app/build/outputs/apk/release/app-release.apk"
    local apksigner
    apksigner="$(ls -d "${ANDROID_HOME:?Set ANDROID_HOME}"/build-tools/* | sort -V | tail -1)/apksigner"
    "$apksigner" verify --print-certs "$apk" | tee /tmp/mako-apk-certs.txt
    grep -q 15bac3c8dbae3ed4ce090bdd2921389a46338437e099c7a38b02939ea8734415 /tmp/mako-apk-certs.txt
    rm -f /tmp/mako-apk-certs.txt
    cp "$apk" "$OUT/Mako_${V}_android.apk"
  )
}

build_roku() {
  echo "==> Building Roku package..."
  (
    cd "$ROOT"
    pnpm --filter @mako/roku package
    cp "$ROOT/release/mako-roku.zip" "$OUT/Mako_${V}_roku.zip"
  )
}

build_tv() {
  echo "==> Building LG and Samsung TV packages..."
  (
    cd "$ROOT"
    pnpm --filter @mako/tv check
    pnpm --filter @mako/tv package
    pnpm --filter @mako/native tv
    cp "$ROOT/release/mako-lg.ipk" "$OUT/Mako_${V}_lg.ipk"
    cp "$ROOT/release/mako-samsung.wgt" "$OUT/Mako_${V}_samsung.wgt"
  )
}

want linux   && build_linux
want arch    && build_arch
want android && build_android
want roku    && build_roku
want tv      && build_tv

if [ -n "$EXTRA_DIR" ]; then
  echo "==> Copying extra artifacts from $EXTRA_DIR..."
  find "$EXTRA_DIR" -maxdepth 2 -type f \( -name '*.exe' -o -name '*.dmg' -o -name '*.deb' -o -name '*.rpm' -o -name '*.apk' -o -name '*.pkg.tar.zst' -o -name '*.zip' -o -name '*.ipk' -o -name '*.wgt' \) -exec cp {} "$OUT/" \;
fi

echo "==> Artifacts in $OUT:"
ls -lh "$OUT"

if [ "$PUBLISH" -eq 1 ]; then
  echo "==> Signing SHA256SUMS and publishing GitHub Release v$V..."
  if [ -n "${UPDATE_KEY_FILE:-}" ]; then
    export KEY="$(cat "$UPDATE_KEY_FILE")"
  elif [ -n "${UPDATE_KEY:-}" ]; then
    export KEY="$UPDATE_KEY"
  else
    echo "Set UPDATE_KEY_FILE or UPDATE_KEY to sign SHA256SUMS." >&2
    exit 1
  fi

  rm -f "$OUT/SHA256SUMS" "$OUT/SHA256SUMS.sig"
  (cd "$OUT" && sha256sum * > SHA256SUMS && cat SHA256SUMS)
  bash "$ROOT/scripts/sign.sh" "$OUT/SHA256SUMS"

  NOTES="$(mktemp "${TMPDIR:-/tmp}/mako-notes-$V.XXXXXX.md")"
  trap 'rm -f "$NOTES"' EXIT
  awk -v v="$V" '/^## /{on = $2 == v; next} on' "$ROOT/CHANGELOG.md" > "$NOTES"

  gh release create "v$V" --verify-tag --title "Mako $V" --notes-file "$NOTES" "$OUT"/*
fi

if [ "$WITH_DOCKER" -eq 1 ]; then
  bash "$ROOT/scripts/docker.sh" "$V"
fi
