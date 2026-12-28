#!/bin/sh
# package-app.sh: builds "Kira Space.app" (the GPUI shell plus the Go backend and runners) and its
# disk image under apps/kira-space/bin. cargo-packager assembles, signs ad hoc and writes the image.
# Usage: scripts/package-app.sh            macOS arm64: app, signature, DMG
#        scripts/package-app.sh --stage    any OS: the same tree from host binaries, without
#                                          compiled icon assets or a DMG, in bin/stage; unsigned
#                                          off macOS
#        --profile <name>                  cargo profile of the shell, default release; with or
#                                          without --stage
# A failed run leaves the previous bundle in place.
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"
cd "$ROOT_DIR"

die() {
  echo "package-app.sh: $1" >&2
  exit 1
}

usage() { die "usage: package-app.sh [--stage] [--profile <name>]"; }

STAGE=0
PROFILE=release
while [ $# -gt 0 ]; do
  case "$1" in
    --stage) STAGE=1 ;;
    --profile)
      case "${2:-}" in '' | -*) usage ;; esac
      PROFILE="$2"
      shift
      ;;
    *) usage ;;
  esac
  shift
done

APP_DIR="$ROOT_DIR/apps/kira-space"
BUILD="$APP_DIR/build"
APP_NAME="Kira Space"
OS="$(uname -s)"
MACOS_MIN=26.0

if [ "$STAGE" = 0 ]; then
  [ "$OS" = Darwin ] || die "the release bundle builds on macOS only; use --stage elsewhere"
  [ "$(uname -m)" = arm64 ] || die "the release bundle builds on Apple Silicon only"
  [ -x /usr/bin/actool ] || die "/usr/bin/actool not found; install Xcode 26+"
  xcrun metal --version >/dev/null 2>&1 ||
    die "no Metal compiler; run 'xcodebuild -downloadComponent MetalToolchain'"
fi
require_cmd cargo "install rustup from https://rustup.rs"
require_cmd go "install Go from https://go.dev/dl"
require_cmd bun "install it from https://bun.sh"

VERSION="$(sed -n 's/^  version: *"\([^"]*\)".*/\1/p' "$BUILD/config.yml" | head -1)"
[ -n "$VERSION" ] || die "no info.version in $BUILD/config.yml"

PACKAGER="$(sh scripts/build-gate.sh build sh scripts/install-cargo-packager.sh)"

# The backend embeds the phone app; there is no desktop web UI to build.
bun run build:mobile

export KIRA_APP_VERSION="$VERSION"
if [ "$OS" = Darwin ]; then
  export MACOSX_DEPLOYMENT_TARGET="$MACOS_MIN"
  export CGO_CFLAGS="-mmacosx-version-min=$MACOS_MIN"
  export CGO_LDFLAGS="-mmacosx-version-min=$MACOS_MIN"
fi
sh scripts/cargo.sh build --profile "$PROFILE" --locked -p kira-app
SHELL_BIN="$(sh scripts/cargo.sh target-dir)/$PROFILE/kira-app"

mkdir -p "$APP_DIR/bin"
WORK="$(mktemp -d "$APP_DIR/bin/.package.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
trap 'exit 130' INT TERM HUP
IN="$WORK/in"
RESOURCES="$IN/resources"
mkdir -p "$IN/bin" "$RESOURCES" "$WORK/out"

cp "$SHELL_BIN" "$IN/bin/$APP_NAME"

# Never `server` on macOS: it compiles the file handlers out. A Linux stage takes it to resolve
# the host's git.
TAGS=production
[ "$OS" = Darwin ] || TAGS=production,server
CGO_ENABLED=1 sh scripts/build-gate.sh build go build -tags "$TAGS" -trimpath -buildvcs=false \
  -ldflags="-w -s -X github.com/kirathecat/kira-studio/apps/kira-space/internal/buildinfo.Version=$VERSION" \
  -o "$IN/bin/kira-backend" ./apps/kira-space/cmd/kira-backend

for target in darwin-arm64 linux-amd64 linux-arm64; do
  GOOS="${target%-*}" GOARCH="${target#*-}" CGO_ENABLED=0 sh scripts/build-gate.sh build \
    go build -trimpath -buildvcs=false -ldflags="-w -s -X main.version=$VERSION" \
    -o "$RESOURCES/runner/$target/kira-runner" ./apps/kira-space/cmd/kira-runner
done

cp "$BUILD/darwin/icons.icns" "$IN/"
if [ "$STAGE" = 0 ]; then
  # actool also writes an .icns; only Assets.car is taken, the tracked icons.icns stays.
  mkdir "$WORK/assets"
  /usr/bin/actool "$BUILD/appicon-xmas.icon" --compile "$WORK/assets" \
    --notices --warnings --errors \
    --output-partial-info-plist "$WORK/assets/partial.plist" \
    --app-icon appicon-xmas --enable-on-demand-resources NO --development-region en \
    --target-device mac --minimum-deployment-target "$MACOS_MIN" --platform macosx >"$WORK/actool.log" ||
    die "actool failed: $(cat "$WORK/actool.log")"
  [ -f "$WORK/assets/Assets.car" ] || die "actool wrote no Assets.car: $(cat "$WORK/actool.log")"
  cp "$WORK/assets/Assets.car" "$RESOURCES/"
fi

PLIST="$IN/Info.plist"
cp "$BUILD/darwin/Info.plist" "$PLIST"
if [ -x /usr/libexec/PlistBuddy ]; then
  /usr/libexec/PlistBuddy \
    -c "Set :CFBundleShortVersionString $VERSION" \
    -c "Set :CFBundleVersion $VERSION" "$PLIST"
else
  awk -v version="$VERSION" '
    stamp { sub(/<string>[^<]*<\/string>/, "<string>" version "</string>"); stamp = 0 }
    /<key>CFBundle(ShortVersionString|Version)<\/key>/ { stamp = 1 }
    { print }
  ' "$BUILD/darwin/Info.plist" >"$PLIST"
fi
{
  printf 'version = "%s"\n' "$VERSION"
  cat "$BUILD/Packager.toml"
} >"$IN/Packager.toml"

# With CI=true the image gets no Finder window layout; elsewhere macOS may ask for Automation
# access.
FORMATS=app,dmg
[ "$STAGE" = 0 ] || FORMATS=app
"$PACKAGER" --config "$IN/Packager.toml" --out-dir "$WORK/out" --formats "$FORMATS" ||
  die "cargo-packager failed"
APP="$WORK/out/$APP_NAME.app"

for key in CFBundleShortVersionString CFBundleVersion; do
  got="$(sed -n "/<key>$key<\/key>/{n;s/.*<string>\(.*\)<\/string>.*/\1/p;}" "$APP/Contents/Info.plist")"
  [ "$got" = "$VERSION" ] || die "Info.plist $key is '$got' after stamping, want '$VERSION'"
done

if [ "$STAGE" = 0 ]; then
  codesign --verify --deep --strict "$APP" || die "the signed bundle does not verify"
  # cargo-packager names the image <name>_<version>_<arch>.dmg.
  set -- "$WORK/out/$APP_NAME"_*.dmg
  [ -f "$1" ] || die "cargo-packager wrote no disk image"
  DMG="$1"
  OUT="$APP_DIR/bin"
else
  OUT="$APP_DIR/bin/stage"
  mkdir -p "$OUT"
fi

rm -rf "$OUT/$APP_NAME.app"
mv "$APP" "$OUT/$APP_NAME.app"
if [ "$STAGE" = 0 ]; then
  mv -f "$DMG" "$OUT/$APP_NAME.dmg"
fi
echo "package-app.sh: built \"$OUT/$APP_NAME.app\" version $VERSION"
