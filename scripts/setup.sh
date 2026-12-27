#!/bin/sh
# setup.sh readies a clone for building: Bun workspace, Go module and patched crates. Wired as
# `prepackage`.
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"

require_cmd bun "install it from https://bun.sh"
require_cmd go "install Go first (your OS package manager, or go.dev), then re-run"

echo "setup: bun install (workspace root + every apps/*/frontend)"
(cd "$ROOT_DIR" && bun install)

echo "setup: go mod download"
(cd "$ROOT_DIR" && retry 3 0 go mod download)

# An editor's rust-analyzer reads the patched crates before the first build expands them.
echo "setup: patched Rust crates"
sh "$SCRIPT_DIR/patched-crates.sh"
