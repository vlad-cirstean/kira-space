#!/bin/sh
# package-smoke.sh: starts the staged bundle on a virtual X server with a throwaway home. Passes
# when the shell starts the backend inside the bundle and shows a window, the version and a runner
# resolve from the bundle, and Quit ends both processes. Linux only.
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
require_cmd xdotool "install xdotool"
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
  # The runner daemon outlives the app by design; its command line names this run's home.
  for _pid in $BACKEND_PID $SHELL_PID $(pgrep -f "$WORK/home/runner" || true); do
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
window=""
while [ "$tries" -lt 60 ]; do
  alive "$SHELL_PID" || die "the app exited while starting"
  BACKEND_PID="$(pgrep -P "$SHELL_PID" -x kira-backend || true)"
  window="$(xdotool search --onlyvisible --name . 2>/dev/null | head -1 || true)"
  [ -z "$BACKEND_PID" ] || [ -z "$window" ] || break
  tries=$((tries + 1))
  sleep 1
done
[ -n "$BACKEND_PID" ] || die "no backend process after 60 s"
[ -n "$window" ] || die "no window after 60 s"
# The launch failure window also is a window: the backend must still run a while later.
sleep 5
alive "$BACKEND_PID" || die "the backend did not stay up"
! grep -q 'cannot start the backend\|backend is missing' "$LOG" || die "the app shows its launch failure window"

backend_exe="$(readlink -f "/proc/$BACKEND_PID/exe")"
[ "$backend_exe" = "$APP/Contents/MacOS/kira-backend" ] || die "the backend is $backend_exe, not the bundle's"
got="$("$backend_exe" --version </dev/null)"
[ "$got" = "$VERSION" ] || die "version is '$got', want '$VERSION'"
# The backend installs the bundle's runner into the home and starts it.
pgrep -f "$WORK/home/runner/$VERSION/kira-runner daemon" >/dev/null || die "no runner daemon from the bundle"

# The app's own Quit, as a user presses it. No window manager runs, so the focus is set by hand.
xdotool windowfocus --sync "$window"
xdotool key ctrl+q
tries=0
while alive "$SHELL_PID" || alive "$BACKEND_PID"; do
  [ "$tries" -lt 40 ] || die "processes left after Quit"
  tries=$((tries + 1))
  sleep 1
done

echo "package-smoke.sh: passed, version $VERSION"
