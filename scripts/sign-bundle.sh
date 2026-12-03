#!/bin/sh
# sign-bundle.sh: one deep codesign over the whole bundle. Every adapter, Kafka included, is served in-process by native
# Go, so there is no vendored node binary or native module to sign individually.
#
# Paths follow <app dir>/build/darwin/Taskfile.yml's create:app:bundle output layout. macOS only.
#
# Takes the app dir (relative to the repo root) and app name as $1/$2; the defaults are the one app, apps/kira-space/"Kira
# Space".
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"

APP_DIR="${1:-apps/kira-space}"
APP_NAME="${2:-Kira Space}"

APP="$ROOT_DIR/$APP_DIR/bin/$APP_NAME.app"
DMG="$ROOT_DIR/$APP_DIR/bin/$APP_NAME.dmg"

if [ ! -d "$APP" ]; then
  echo "sign-bundle.sh: \"$APP\" not found — run 'cd $APP_DIR && wails3 task darwin:package:dmg' first" >&2
  exit 1
fi

if [ "$(uname -s)" != "Darwin" ]; then
  echo "sign-bundle.sh: codesign is macOS-only; nothing to do on $(uname -s)" >&2
  exit 1
fi

codesign --force --deep --sign - "$APP"
codesign --verify --deep --strict "$APP"

echo "sign-bundle.sh: signed and verified \"$APP\""

# P10: the shipped artifact is the .dmg, so it carries a signature of its own. The copy of the
# .app *inside* it is already signed — `create:app:bundle` runs `codesign:adhoc` before
# `create:dmg` copies the bundle in — and re-signing the outer .app above cannot reach that copy,
# which is why the order matters and why this signs the image rather than rebuilding it. A disk
# image is a flat file: `--deep` has nothing to recurse into, so it is deliberately absent here.
if [ -f "$DMG" ]; then
  codesign --force --sign - "$DMG"
  codesign --verify --strict "$DMG"
  echo "sign-bundle.sh: signed and verified \"$DMG\""
else
  echo "sign-bundle.sh: no \"$DMG\" to sign — 'wails3 task darwin:package' builds only the .app; 'darwin:package:dmg' builds both" >&2
fi
