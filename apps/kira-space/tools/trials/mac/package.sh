#!/bin/sh
# Builds "Kira Trial.app", signed ad hoc as the real app is, and zips it. macOS arm64 only.
# Usage: package.sh <output directory>
set -eu

HERE="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
ROOT="$(CDPATH= cd -- "$HERE/../../../../.." && pwd)"
[ "$(uname -s)-$(uname -m)" = Darwin-arm64 ] || {
  echo "package.sh: macOS on Apple Silicon only" >&2
  exit 1
}
[ $# = 1 ] || {
  echo "usage: package.sh <output directory>" >&2
  exit 1
}
mkdir -p "$1"
OUT="$(CDPATH= cd -- "$1" && pwd)"
cd "$ROOT"

export MACOSX_DEPLOYMENT_TARGET=26.0
export CGO_CFLAGS=-mmacosx-version-min=26.0
export CGO_LDFLAGS=-mmacosx-version-min=26.0

PACKAGER="$(sh scripts/build-gate.sh build sh scripts/install-cargo-packager.sh)"
MANIFEST=../kira-space/tools/trials/Cargo.toml
sh scripts/cargo.sh build --release --locked --manifest-path "$MANIFEST" -p trial-mac -p trial-proc
TARGET="$(sh scripts/cargo.sh target-dir)/release"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/bin" "$WORK/out"
cp "$TARGET/kira-trial" "$TARGET/trial-shell" "$WORK/bin/"
CGO_ENABLED=1 sh scripts/build-gate.sh build go build -trimpath -buildvcs=false \
  -o "$WORK/bin/trial-keymaker" ./apps/kira-space/tools/trials/mac/peer
# The reader has to be another program than the one that made the item, as the app's data program
# is. An ad hoc signature names the bytes, so the bytes differ.
CGO_ENABLED=1 sh scripts/build-gate.sh build go build -trimpath -buildvcs=false \
  -ldflags '-X main.program=reader' -o "$WORK/bin/trial-keyreader" ./apps/kira-space/tools/trials/mac/peer
cmp -s "$WORK/bin/trial-keymaker" "$WORK/bin/trial-keyreader" && {
  echo "package.sh: reader and maker are the same program" >&2
  exit 1
}
cp "$HERE/Packager.toml" "$HERE/Info.plist" "$WORK/"

"$PACKAGER" --config "$WORK/Packager.toml" --out-dir "$WORK/out" --formats app
APP="$WORK/out/Kira Trial.app"
codesign --verify --deep --strict "$APP"
ditto -c -k --keepParent "$APP" "$OUT/Kira-Trial.zip"
echo "package.sh: wrote $OUT/Kira-Trial.zip"
