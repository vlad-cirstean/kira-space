#!/bin/sh
# dev.sh — builds the GPUI app and its data program, then runs the app from the checkout.
# Usage: scripts/dev.sh [kira-app args...]
# Debug build, no hot reload: rerun after a change. KIRA_SPACE_HOME keeps it off ~/.kira-space.
set -eu
cd "$(git rev-parse --show-toplevel)"

sh scripts/cargo.sh build --locked -p kira-app
# The app starts the kira-data beside its own binary.
bin="$(sh scripts/cargo.sh target-dir)/debug"
sh scripts/build-gate.sh build go build -o "$bin/kira-data" ./apps/kira-space/cmd/kira-data

# Started directly: through `cargo run` it would keep the compile gate.
exec "$bin/kira-app" "$@"
