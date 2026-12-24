#!/bin/sh
# sign-bundle.sh: ad-hoc signs one .app, inside out, or one .dmg, and verifies it. macOS only.
# Usage: scripts/sign-bundle.sh <path.app|path.dmg>
#        scripts/sign-bundle.sh <app dir> <name>    <app dir>/bin/<name>.app and .dmg
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"

die() {
  echo "sign-bundle.sh: $1" >&2
  exit 1
}

sign_image() {
  codesign --force --sign - "$1"
  codesign --verify --strict "$1"
  echo "sign-bundle.sh: signed and verified \"$1\""
}

sign_app() {
  # Inner code first: the outer signature seals it. No --deep, which would replace the backend's
  # identifier.
  runner="$1/Contents/Resources/runner/darwin-arm64/kira-runner"
  [ ! -f "$runner" ] || codesign --force --sign - "$runner"
  backend="$1/Contents/MacOS/kira-backend"
  [ ! -f "$backend" ] || codesign --force --sign - --identifier com.kirathecat.kira-space.backend "$backend"
  codesign --force --sign - "$1"
  codesign --verify --deep --strict "$1"
  echo "sign-bundle.sh: signed and verified \"$1\""
}

[ "$(uname -s)" = "Darwin" ] || die "codesign is macOS-only; nothing to do on $(uname -s)"

case "${1:-}" in
  *.app)
    [ -d "$1" ] || die "\"$1\" not found"
    sign_app "$1"
    ;;
  *.dmg)
    [ -f "$1" ] || die "\"$1\" not found"
    sign_image "$1"
    ;;
  *)
    base="$ROOT_DIR/${1:-apps/kira-space}/bin/${2:-Kira Space}"
    [ -d "$base.app" ] || die "\"$base.app\" not found"
    sign_app "$base.app"
    # The .app inside the image was signed before it was copied; the image is signed on its own.
    if [ -f "$base.dmg" ]; then
      sign_image "$base.dmg"
    fi
    ;;
esac
