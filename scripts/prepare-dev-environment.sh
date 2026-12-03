#!/bin/sh
# Idempotent — safe to re-run, cheap when already done.
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"

sh "$SCRIPT_DIR/prepare-worktree.sh"
sh "$SCRIPT_DIR/prepare-ui-tests.sh"
sh "$SCRIPT_DIR/codegraph-setup.sh"
sh "$SCRIPT_DIR/rtk-setup.sh"

echo "prepare-dev-environment: done"
