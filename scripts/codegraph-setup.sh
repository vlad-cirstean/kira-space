#!/bin/sh
# codegraph-setup.sh: installs and initializes CodeGraph, https://github.com/colbymchenry/codegraph.
# Run once per fresh worktree before spawning a Claude session into it; never as a SessionStart hook.
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"

cd "$ROOT_DIR"

if ! command -v codegraph >/dev/null 2>&1; then
  npm install -g @colbymchenry/codegraph
fi

require_cmd codegraph "npm install failed to put it on PATH"

if [ -d ".codegraph" ]; then
  codegraph sync .
else
  codegraph init .
fi

codegraph status .
