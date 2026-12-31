#!/bin/bash
# Builds the server Docker image for amd64 and arm64 and pushes it to ghcr.io, without GitHub Actions.
# Usage: bash scripts/docker.sh [version] [--no-push]
set -euo pipefail

IMAGE="ghcr.io/brydenisnotsmart/mako"
BUILDER="mako"
PUSH=1
V=""

for arg in "$@"; do
  case "$arg" in
    --no-push) PUSH=0 ;;
    -h|--help)
      echo "Usage: bash scripts/docker.sh [version] [--no-push]"
      exit 0
      ;;
    *) V="$arg" ;;
  esac
done

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
V="${V:-$(node "$ROOT/scripts/version.mjs")}"
TAG="v$V"

git -C "$ROOT" rev-parse --verify "refs/tags/$TAG" >/dev/null 2>&1 || {
  echo "Tag $TAG does not exist." >&2
  exit 1
}

# Register arm64 emulation once per reboot so buildx can build arm64 on x86_64.
if [ "$(uname -m)" = "x86_64" ] && [ ! -f /proc/sys/fs/binfmt_misc/qemu-aarch64 ]; then
  echo "Enabling arm64 emulation via binfmt..."
  docker run --privileged --rm tonistiigi/binfmt --install arm64
fi

# A docker-container builder is required to push multi-arch manifests.
if ! docker buildx inspect "$BUILDER" >/dev/null 2>&1; then
  echo "Creating buildx builder '$BUILDER'..."
  docker buildx create --name "$BUILDER" --driver docker-container --bootstrap
else
  docker buildx inspect "$BUILDER" --bootstrap >/dev/null
fi

WORKTREE="$(mktemp -d "${TMPDIR:-/tmp}/mako-docker-$V.XXXXXX")"
SMOKE_NAME="mako-smoke-$$"
cleanup() {
  docker rm -f "$SMOKE_NAME" >/dev/null 2>&1 || true
  git -C "$ROOT" worktree remove --force "$WORKTREE" >/dev/null 2>&1 || rm -rf "$WORKTREE"
}
trap cleanup EXIT

echo "Checking out $TAG into $WORKTREE..."
git -C "$ROOT" worktree add --detach --quiet "$WORKTREE" "$TAG"

smoke_test() {
  local arch="$1"
  local img="mako:test-$arch"
  echo "Building and smoke-testing linux/$arch..."
  docker buildx build --builder "$BUILDER" \
    --platform "linux/$arch" \
    --provenance=false \
    --load \
    -t "$img" \
    "$WORKTREE"

  docker rm -f "$SMOKE_NAME" >/dev/null 2>&1 || true
  docker run -d --name "$SMOKE_NAME" --platform "linux/$arch" -p 127.0.0.1::8470 "$img" >/dev/null
  local port
  port="$(docker port "$SMOKE_NAME" 8470/tcp | head -1 | awk -F: '{print $NF}')"

  curl -fsS --retry 30 --retry-delay 1 --retry-all-errors -o /dev/null "http://127.0.0.1:$port/" || {
    docker logs "$SMOKE_NAME"
    exit 1
  }
  curl -fsS -o /dev/null "http://127.0.0.1:$port/tv"
  docker exec "$SMOKE_NAME" sh -c 'ffmpeg -version | head -1 && ffprobe -version | head -1 && command -v comskip'
  docker rm -f "$SMOKE_NAME" >/dev/null 2>&1 || true
}

smoke_test amd64
smoke_test arm64

if [ "$PUSH" -eq 0 ]; then
  echo "Smoke tests passed for amd64 and arm64 (--no-push set)."
  exit 0
fi

# Log into ghcr.io if needed using GHCR_TOKEN or gh auth token.
if [ -n "${GHCR_TOKEN:-}" ]; then
  printf '%s\n' "$GHCR_TOKEN" | docker login ghcr.io -u "${GHCR_USER:-BrydenIsNotSmart}" --password-stdin
elif ! grep -q '"ghcr.io"' "${DOCKER_CONFIG:-$HOME/.docker}/config.json" 2>/dev/null; then
  if gh auth status 2>&1 | grep -q 'write:packages'; then
    gh auth token | docker login ghcr.io -u "$(gh api user -q .login)" --password-stdin
  else
    echo "Not logged in to ghcr.io and gh token lacks write:packages." >&2
    echo "Run: gh auth refresh -s write:packages  (or pass GHCR_TOKEN=...)" >&2
    exit 1
  fi
fi

TAGS=(-t "$IMAGE:$V")
LATEST_TAG="$(gh api repos/BrydenIsNotSmart/mako/releases/latest -q .tag_name 2>/dev/null || true)"
if [ "$LATEST_TAG" = "$TAG" ]; then
  TAGS+=(-t "$IMAGE:latest")
fi

echo "Pushing multi-arch image (${TAGS[*]})..."
docker buildx build --builder "$BUILDER" \
  --platform linux/amd64,linux/arm64 \
  --provenance=false \
  --label "org.opencontainers.image.title=Mako" \
  --label "org.opencontainers.image.description=Media server for your home: movies, TV shows, music and live TV" \
  --label "org.opencontainers.image.source=https://github.com/BrydenIsNotSmart/mako" \
  --label "org.opencontainers.image.version=$V" \
  --label "org.opencontainers.image.licenses=AGPL-3.0-only" \
  "${TAGS[@]}" \
  --push \
  "$WORKTREE"

docker buildx imagetools inspect "$IMAGE:$V"

# Verify public visibility with an anonymous check.
ANON_CFG="$(mktemp -d)"
if ! DOCKER_CONFIG="$ANON_CFG" docker buildx imagetools inspect "$IMAGE:$V" >/dev/null 2>&1; then
  rm -rf "$ANON_CFG"
  echo "Warning: $IMAGE:$V pushed, but is not public yet." >&2
  echo "Make it public at: https://github.com/users/BrydenIsNotSmart/packages/container/mako/settings" >&2
else
  rm -rf "$ANON_CFG"
  echo "Verified $IMAGE:$V is live and publicly pullable."
fi
