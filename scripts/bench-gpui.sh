#!/bin/sh
# bench-gpui.sh: builds kira-bench and the backend, runs every subject in a real window under
# Xvfb, and judges the medians against apps/kira-space-gpui/bench/limits.json.
# Usage: scripts/bench-gpui.sh [subject...]   subjects: the first word of a case below, or `ui` for
# the specs of apps/kira-space/tests/perf/gpui on a release kira-testhost
# KIRA_BENCH_OUT keeps the raw lines, KIRA_BENCH_RUNS sets the runs per case (3).
set -eu
cd "$(git rev-parse --show-toplevel)"
# Nothing may compile while this measures, and this builds first: one exclusive section.
exec sh scripts/build-gate.sh batch sh -eu -c '
  out="${KIRA_BENCH_OUT:-$(mktemp)}"
  runs="${KIRA_BENCH_RUNS:-3}"
  : >"$out"
  home="$(mktemp -d)"
  trap "rm -rf \"$home\"" EXIT

  sh scripts/cargo.sh build --release --locked -p kira-bench
  target="$(sh scripts/cargo.sh target-dir)/release"
  backend="$target/kira-bench-backend"
  go build -o "$backend" ./apps/kira-space/cmd/kira-backend
  # Every run gets a fresh HOME; a shader cache of their own keeps start-up figures warm and alike.
  export MESA_SHADER_CACHE_DIR="$target/kira-bench-shaders"

  wanted=" $* "
  while read -r subject args; do
    case "$wanted" in
      "  " | *" $subject "*) ;;
      *) continue ;;
    esac
    # Counts, not times: one run tells.
    case "$subject $args" in
      growth* | *--idle*) times=1 ;;
      *) times=$runs ;;
    esac
    run=0
    while [ "$run" -lt "$times" ]; do
      run=$((run + 1))
      echo "bench-gpui: $subject $args ($run/$times)" >&2
      rm -rf "$home/data" && mkdir -p "$home/data"
      # shellcheck disable=SC2086
      HOME="$home" KIRA_SPACE_HOME="$home/data" timeout 1800 \
        xvfb-run -a -s "-screen 0 1280x800x24" "$target/kira-bench" "$subject" $args </dev/null >"$home/lines"
      # An idle run repeats the open figures, which must not enter the medians of the timed runs.
      case "$args" in
        *--idle*) grep \"idle_draws\" "$home/lines" >>"$out" ;;
        *) cat "$home/lines" >>"$out" ;;
      esac
    done
  done <<CASES
grid --rows 100000
grid --rows 1000000
grid --rows 1000000 --cols 200
grid --rows 1000 --cols 61
editor-small
editor-large
response-large
diff-split
diff-unified
terminal
graph --rows 1000 --lanes repo
graph --rows 4400 --lanes repo
graph --rows 49000 --lanes repo
graph --rows 50000 --lanes repo
graph --rows 200000 --lanes repo
graph --rows 1000 --lanes busy
graph --rows 4400 --lanes busy
graph --rows 49000 --lanes busy
graph --rows 50000 --lanes busy
graph --rows 200000 --lanes busy
log --rows 100000
start --backend $backend
grid --rows 1000000 --idle
editor-small --idle
diff-split --idle
diff-unified --idle
terminal --idle
graph --rows 1000 --lanes repo --idle
graph --rows 1000 --lanes busy --idle
log --rows 100000 --idle
start --backend $backend --idle
growth
CASES
  echo "bench-gpui: raw lines in $out" >&2
  status=0
  if [ -s "$out" ]; then
    bun scripts/bench-gpui-judge.ts "$out" apps/kira-space-gpui/bench/limits.json || status=1
  fi
  # The budgets timed over the test host: its specs hold their own limits.
  case "$wanted" in
    "  " | *" ui "*)
      sh scripts/cargo.sh build --release --locked -p kira-testhost@0.0.0
      # Its own link: another worktree builds to the same path.
      host="$PWD/apps/kira-space-gpui/.wrappers/kira-testhost-release"
      mkdir -p "$(dirname "$host")"
      cp -f "$target/kira-testhost" "$host"
      KIRA_TESTHOST="$host" node_modules/.bin/playwright test \
        --config=apps/kira-space/playwright.gpui-perf.config.ts || status=1
      ;;
  esac
  exit "$status"
' bench-gpui "$@"
