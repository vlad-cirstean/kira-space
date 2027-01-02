#!/bin/sh
# package-smoke.sh: starts the staged bundle on a virtual X server with a throwaway home. Passes
# when the app starts one data program from inside the bundle and neither outlives a terminate.
# The window, Quit and runner checks are held; a run's last lines name their phases. Linux only.
# Usage: scripts/package-app.sh --stage && scripts/package-smoke.sh [<app>]
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"

die() {
  echo "package-smoke.sh: $1" >&2
  [ ! -s "${LOG:-}" ] || tail -20 "$LOG" >&2
  exit 1
}

[ "$(uname -s)" = Linux ] || die "runs on Linux only"
require_cmd xvfb-run "install xvfb"
if [ "${KIRA_SMOKE_X:-}" != 1 ]; then
  KIRA_SMOKE_X=1 exec xvfb-run -a sh "$SCRIPT_DIR/package-smoke.sh" "$@"
fi

APP="${1:-$ROOT_DIR/apps/kira-space/bin/stage/Kira Space.app}"
[ -d "$APP" ] || die "\"$APP\" not found; run scripts/package-app.sh --stage"
APP="$(CDPATH= cd -- "$APP" && pwd -P)"
VERSION="$(sed -n 's/^  version: *"\([^"]*\)".*/\1/p' "$ROOT_DIR/apps/kira-space/build/config.yml" | head -1)"

WORK="$(mktemp -d)"
LOG="$WORK/app.log"
SHELL_PID=""
BACKEND_PID=""

alive() {
  # A zombie still answers kill -0.
  [ -n "$1" ] && [ -r "/proc/$1/status" ] && ! grep -q '^State:[[:space:]]*Z' "/proc/$1/status"
}

# Only what this script started.
cleanup() {
  for _pid in $BACKEND_PID $SHELL_PID; do
    ! alive "$_pid" || kill -KILL "$_pid" 2>/dev/null || true
  done
  rm -rf "$WORK"
}
trap cleanup EXIT
trap 'exit 130' INT TERM HUP

mkdir "$WORK/user" "$WORK/home"
HOME="$WORK/user" KIRA_SPACE_HOME="$WORK/home" "$APP/Contents/MacOS/Kira Space" >"$LOG" 2>&1 &
SHELL_PID=$!

tries=0
while [ "$tries" -lt 60 ]; do
  alive "$SHELL_PID" || die "the app exited while starting"
  BACKEND_PID="$(pgrep -P "$SHELL_PID" -x kira-data || true)"
  [ -z "$BACKEND_PID" ] || break
  tries=$((tries + 1))
  sleep 1
done
[ -n "$BACKEND_PID" ] || die "no data program after 60 s"
[ "$(printf '%s\n' "$BACKEND_PID" | grep -c .)" -eq 1 ] || die "more than one data program: $BACKEND_PID"
# It must still run a while later.
sleep 5
alive "$SHELL_PID" || die "the app did not stay up"
alive "$BACKEND_PID" || die "the data program did not stay up"
! grep -q 'cannot start the backend\|data program is missing' "$LOG" || die "the app shows its launch failure window"

backend_exe="$(readlink -f "/proc/$BACKEND_PID/exe")"
[ "$backend_exe" = "$APP/Contents/MacOS/kira-data" ] || die "the data program is $backend_exe, not the bundle's"

kill -TERM "$SHELL_PID"
tries=0
while alive "$SHELL_PID" || alive "$BACKEND_PID"; do
  [ "$tries" -lt 40 ] || die "processes left after terminate"
  tries=$((tries + 1))
  sleep 1
done

echo "package-smoke.sh: held until P1027: a window shows and Quit ends both processes"
echo "package-smoke.sh: held until P1033: a runner resolves from the bundle"
echo "package-smoke.sh: passed, version $VERSION"
