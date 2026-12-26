#!/bin/sh
# dev.sh — builds kira-backend and the GPUI app, then runs it from the checkout.
# Usage: scripts/dev.sh [kira-app args...]
# Debug build, no hot reload: rerun after a change. KIRA_SPACE_HOME keeps it off ~/.kira-space.
set -eu
cd "$(git rev-parse --show-toplevel)"

bun install --frozen-lockfile
# The backend embeds the built phone app.
bun run build:mobile

sh scripts/cargo.sh build --locked -p kira-app
# The app starts the kira-backend beside its own binary.
bin="$(sh scripts/cargo.sh target-dir)/debug"

# Never `server` on macOS: it compiles the file handlers out. Elsewhere it keeps the backend off
# the webview toolkit.
tags=server
[ "$(uname -s)" != Darwin ] || tags=
sh scripts/build-gate.sh build go build -tags "$tags" -o "$bin/kira-backend" \
  ./apps/kira-space/cmd/kira-backend

# Started directly: through `cargo run` it would keep the compile gate.
exec "$bin/kira-app" "$@"
