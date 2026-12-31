#!/bin/bash
# Deploys apps/site (plus compose.yaml) straight to Cloudflare Pages, without GitHub Actions.
# First time: npx wrangler login && npx wrangler pages project create mako --production-branch main
# Then attach custom domain makoserver.org in Cloudflare Pages -> Custom domains.
# Usage: bash scripts/site.sh [--project NAME] [--dry-run]
set -euo pipefail

PROJECT="${CF_PAGES_PROJECT:-mako}"
DRY_RUN=0

while [ $# -gt 0 ]; do
  case "$1" in
    --project) PROJECT="$2"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    -h|--help)
      echo "Usage: bash scripts/site.sh [--project NAME] [--dry-run]"
      exit 0
      ;;
    *) echo "Unknown argument: $1" >&2; exit 1 ;;
  esac
done

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/mako-site.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT

cp -a "$ROOT/apps/site/." "$STAGE/"
cp "$ROOT/compose.yaml" "$STAGE/compose.yaml"

if [ "$DRY_RUN" -eq 1 ]; then
  echo "Staged $(find "$STAGE" -type f | wc -l) files for Cloudflare Pages project '$PROJECT':"
  ls -la "$STAGE"
  exit 0
fi

WRANGLER=(npx --yes wrangler)
if command -v wrangler >/dev/null 2>&1; then
  WRANGLER=(wrangler)
fi

(
  cd "$STAGE"
  "${WRANGLER[@]}" pages deploy . \
    --project-name "$PROJECT" \
    --branch main \
    --commit-dirty=true
)
