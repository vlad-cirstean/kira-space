#!/bin/sh
# prepare-worktree.sh: readies a fresh checkout so hooks pass and `go build ./...` succeeds.
# Idempotent.
#
# 1-2. `bun install` and `go mod download`, via `scripts/setup.sh`
#
# 3. the phone app, which Kira Space embeds (`//go:embed all:frontend/dist-mobile`)
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"

sh "$SCRIPT_DIR/setup.sh"

MOBILE_DIST="$ROOT_DIR/apps/kira-space/frontend/dist-mobile"
if [ -f "$MOBILE_DIST/index.html" ]; then
  echo "prepare-worktree: apps/kira-space/frontend/dist-mobile already built, skipping"
else
  echo "prepare-worktree: bun run build:mobile (apps/kira-space/frontend)"
  (cd "$ROOT_DIR/apps/kira-space/frontend" && bun run build:mobile)
fi

echo "prepare-worktree: done — hooks and go build ./... are ready"
