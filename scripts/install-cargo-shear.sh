#!/bin/sh
# install-cargo-shear.sh — puts the pinned cargo-shear (MIT) under .tools/ and prints its path.
# Cargo's own `unused_dependencies` lint passes a dependency that another dependency also pulls
# in, so the unused-dependency check needs a tool that reads the sources.
set -eu

VERSION=1.14.1
ROOT="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
DIR="$ROOT/.tools/cargo-shear-$VERSION"

if [ ! -x "$DIR/bin/cargo-shear" ]; then
  # Run from the workspace so rustup picks the pinned toolchain.
  (cd "$ROOT/apps/kira-space-gpui" &&
    cargo install cargo-shear --version "$VERSION" --locked --root "$DIR") >&2
fi
echo "$DIR/bin/cargo-shear"
