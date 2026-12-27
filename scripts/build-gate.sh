#!/bin/sh
# build-gate.sh: keeps compiles and timed test batches apart, across every worktree.
# Usage: scripts/build-gate.sh batch <command...>   exclusive: nothing compiles while it runs
#        scripts/build-gate.sh build <command...>   shared: compiles run together
# Locks are kernel locks, so a crash never leaves one stale. A blocked call prints one line and
# waits, without a timeout. A command under the gate exports KIRA_BUILD_GATE=held, so nested calls
# pass. Children inherit the lock: never start a long-lived process through it.
# Without flock (macOS) the command runs unguarded.
set -eu

case "${1:-}" in
  batch) flag=-x ;;
  build) flag=-s ;;
  *)
    echo "usage: build-gate.sh batch|build <command...>" >&2
    exit 2
    ;;
esac
mode=$1
shift
[ $# -gt 0 ] || {
  echo "build-gate.sh: $mode needs a command" >&2
  exit 2
}

if [ "${KIRA_BUILD_GATE:-}" = held ] || ! command -v flock >/dev/null 2>&1; then
  exec "$@"
fi

dir="${XDG_CACHE_HOME:-$HOME/.cache}"
mkdir -p "$dir"
waited=""
announce() {
  [ -n "$waited" ] || echo "build-gate: $mode waits, $1" >&2
  waited=1
}

# Every caller passes the turn file first. A waiting batch keeps it, so later compiles queue behind
# the batch instead of starving it.
exec 8>>"$dir/kira-build.gate.turn"
if ! flock -n -x 8; then
  announce "another caller is queued for the gate"
  flock -x 8
fi
exec 9>>"$dir/kira-build.gate"
if ! flock -n "$flag" 9; then
  if [ "$mode" = batch ]; then
    announce "compiles or a batch are running"
  else
    announce "a test batch holds the gate"
  fi
  flock "$flag" 9
fi
exec 8>&-

KIRA_BUILD_GATE=held
export KIRA_BUILD_GATE
exec "$@"
