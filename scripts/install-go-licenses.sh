#!/bin/sh
# GOTOOLCHAIN must be pinned: `go install pkg@version` ignores the current module, so `auto` would
# pick the tool's own minimum. Not a `go tool`: its requirements would enter the root module graph.
set -e
VERSION=v2.0.1
GOVERSION=go1.27.5
SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"
BIN="$(go env GOPATH)/bin/go-licenses"

# go-licenses prints no version; the build info of the installed binary names toolchain and version.
if [ -x "$BIN" ] && INFO="$(go version -m "$BIN" 2>/dev/null)" &&
  echo "$INFO" | grep -q ": $GOVERSION" && echo "$INFO" | grep -q "go-licenses/v2[[:space:]]*$VERSION"; then
  exit 0
fi
retry 3 0 env GOTOOLCHAIN=$GOVERSION go install "github.com/google/go-licenses/v2@$VERSION"
