#!/bin/sh
# install-cargo-packager.sh — puts the pinned cargo-packager (Apache-2.0 OR MIT, no paid tier;
# build tool, never shipped) under .tools/ and prints its path.
set -eu

VERSION=0.11.8
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
DIR="$ROOT/.tools/cargo-packager-$VERSION"

if [ ! -x "$DIR/bin/cargo-packager" ]; then
  command -v cargo >/dev/null 2>&1 || {
    echo "install-cargo-packager.sh: 'cargo' not found — install rustup from https://rustup.rs" >&2
    exit 1
  }
  # Run from the workspace so rustup picks the pinned toolchain.
  (cd "$ROOT/apps/kira-space-gpui" &&
    cargo install cargo-packager --version "$VERSION" --locked --root "$DIR") >&2
fi
echo "$DIR/bin/cargo-packager"
