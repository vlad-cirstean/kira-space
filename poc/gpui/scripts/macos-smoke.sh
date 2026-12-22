#!/bin/bash
# Builds the examples, then starts each on the session's own display through its automation hook
# (harness/src/hook.rs), checks its marks, clicks and types once and takes a picture. Also runs one
# spec on the in-process host, and tries the global shortcut with a synthetic key.
# Usage: scripts/macos-smoke.sh build|run
# Env: SMOKE_OUT (logs and pictures, /tmp/gpui-smoke), SMOKE_FEATURES (cargo features for every
# build), CARGO_TARGET_DIR (/tmp/gpui-target). Needs bun with the workspace installed (graph data
# and the spec).
# Bash 3.2, the macOS system shell.
set -u

EXAMPLES="hello grid editor terminal mermaid graph windows"

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)" || exit 1
target="${CARGO_TARGET_DIR:-/tmp/gpui-target}"
out="${SMOKE_OUT:-/tmp/gpui-smoke}"
features="${SMOKE_FEATURES:-}"
graph_data=/tmp/gpui-graph
export CARGO_TARGET_DIR="$target"
mkdir -p "$out"
cd "$root" || exit 1

die() {
  echo "macos-smoke: $example: $1" >&2
  exit 1
}

build() {
  failed=0
  : >"$out/build.txt"
  for example in $EXAMPLES testhost; do
    start=$(date +%s)
    # `@0.0.0`: a bare `-p windows` also matches the `windows` crate in the lock.
    if cargo build --locked -p "$example@0.0.0" ${features:+--features "$features"}; then
      size=$(wc -c <"$target/debug/$example" | tr -d ' ')
      echo "$example: built in $(($(date +%s) - start)) s, $size bytes" >>"$out/build.txt"
    else
      echo "$example: build failed" >>"$out/build.txt"
      failed=1
    fi
  done
  cat "$out/build.txt"
  bun examples/graph/scripts/dump.ts "$graph_data" || failed=1
  return "$failed"
}

# Sends one command to window $window. Leaves the answer's `result` in $result, or its error in
# $error and fails.
ask() {
  id=$((id + 1))
  printf '{"id":%d,"window":%d,%s}\n' "$id" "$window" "$1" >&3 || die "cannot write to the example"
  while IFS= read -r -t 60 line <&4; do
    printf '%s\n' "$line" >>"$out/$example.log"
    case "$line" in
      '{'*) ;;
      *) continue ;;
    esac
    [ "$(printf '%s' "$line" | jq -r .id)" = "$id" ] || continue
    error=$(printf '%s' "$line" | jq -r '.error // empty')
    [ -z "$error" ] || return 1
    result=$(printf '%s' "$line" | jq -c .result)
    return 0
  done
  die "no answer to $1"
}

request() {
  ask "$1" || die "$1: $error"
}

# wait_node id [jq test]: repeats until the node exists and passes; windows and pictures arrive
# late. Leaves the node in $result.
wait_node() {
  tries=0
  while :; do
    if ask "\"cmd\":\"find\",\"node\":\"$1\"" &&
      printf '%s' "$result" | jq -e ". != null and (${2:-true})" >/dev/null; then
      return
    fi
    tries=$((tries + 1))
    [ "$tries" -lt 100 ] || die "no mark $1 passing ${2:-true}: ${result:-}${error:-}"
    sleep 0.2
  done
}

# click_at x y [clicks]
click_at() {
  request "\"cmd\":\"mouse\",\"type\":\"move\",\"x\":$1,\"y\":$2"
  count=1
  while [ "$count" -le "${3:-1}" ]; do
    request "\"cmd\":\"mouse\",\"type\":\"down\",\"x\":$1,\"y\":$2,\"clicks\":$count"
    request "\"cmd\":\"mouse\",\"type\":\"up\",\"x\":$1,\"y\":$2,\"clicks\":$count"
    count=$((count + 1))
  done
  request '"cmd":"frame"'
}

# click_node id [clicks]
click_node() {
  wait_node "$1"
  x=$(printf '%s' "$result" | jq '.x + .w / 2')
  y=$(printf '%s' "$result" | jq '.y + .h / 2')
  click_at "$x" "$y" "${2:-1}"
}

# Registration must work; the runner may refuse the synthetic key, so firing is only recorded.
shortcut() {
  wait_node shortcut '.text | endswith("registered")'
  echo "windows: $(printf '%s' "$result" | jq -r .text)" | tee "$out/shortcut.txt"
  command -v osascript >/dev/null || return 0
  osascript -e 'tell application "System Events" to keystroke "k" using {command down, shift down}' \
    >>"$out/shortcut.txt" 2>&1 &
  key=$!
  # A permission prompt would leave osascript waiting.
  (sleep 15 && kill "$key" 2>/dev/null) >/dev/null 2>&1 3>&- 4<&- &
  guard=$!
  if wait "$key"; then
    sleep 2
  fi
  kill "$guard" 2>/dev/null
  request '"cmd":"find","node":"fired"'
  echo "windows: after a synthetic key: $(printf '%s' "$result" | jq -r .text)" |
    tee -a "$out/shortcut.txt"
}

picture() {
  if command -v screencapture >/dev/null && screencapture -x "$out/$example.png"; then
    echo "$example: picture $(wc -c <"$out/$example.png" | tr -d ' ') bytes"
  else
    # The runner may refuse screen capture; marks decide.
    echo "$example: no picture"
  fi
}

drive() {
  case "$example" in
    hello)
      request '"cmd":"frame"'
      click_at 200 200
      request '"cmd":"text","text":"abc"'
      ;;
    grid)
      wait_node grid-status
      click_node grid-cell:0:id
      click_node grid-cell:0:hash 2
      wait_node cell-editor
      request '"cmd":"text","text":"abc"'
      request '"cmd":"key","key":"enter"'
      wait_node grid-cell:0:hash '.text == "abc"'
      ;;
    editor)
      click_node editor
      request '"cmd":"text","text":"abc"'
      ;;
    terminal)
      click_node terminal
      request '"cmd":"text","text":"abc"'
      wait_node terminal-row:0 '.text | contains("abc")'
      ;;
    mermaid)
      click_node diagram
      request '"cmd":"text","text":"abc"'
      ;;
    graph)
      wait_node graph-row:0
      click_node graph-list
      request '"cmd":"wheel","x":300,"y":300,"dx":0,"dy":10000'
      wait_node graph-row:360
      ;;
    windows)
      click_node btn-increment
      wait_node count '.text == "count 1"'
      click_node btn-second
      window=1
      wait_node count '.text == "count 1"'
      wait_node btn-close
      x=$(printf '%s' "$result" | jq '.x + .w / 2')
      y=$(printf '%s' "$result" | jq '.y + .h / 2')
      request "\"cmd\":\"mouse\",\"type\":\"down\",\"x\":$x,\"y\":$y"
      # The window closes on release, so the answer may be "window gone".
      ask "\"cmd\":\"mouse\",\"type\":\"up\",\"x\":$x,\"y\":$y" || true
      window=0
      wait_node windows '.text == "windows 1"'
      shortcut
      ;;
    *) die "no checks for this example" ;;
  esac
}

# Runs in a subshell, so `die` ends one example only.
smoke() {
  pipes=$(mktemp -d) || die "mktemp"
  mkfifo "$pipes/in" "$pipes/out" || die "mkfifo"
  : >"$out/$example.log"
  app=
  trap '[ -z "$app" ] || kill "$app" 2>/dev/null; rm -rf "$pipes"' EXIT
  case "$example" in
    grid) set -- --fixture "$root/examples/grid/testdata/big-rows.json" ;;
    terminal) set -- -- /bin/cat ;;
    mermaid) set -- "$root/examples/mermaid/testdata/flowchart.mmd" ;;
    graph) set -- "$graph_data/repo.bin" ;;
    *) set -- ;;
  esac
  KIRA_POC_HOOK=1 "$target/debug/$example" ${1+"$@"} <"$pipes/in" >"$pipes/out" 2>"$out/$example.err" &
  app=$!
  exec 3>"$pipes/in" 4<"$pipes/out"
  id=0
  window=0
  gpu=
  while IFS= read -r -t 60 line <&4; do
    printf '%s\n' "$line" >>"$out/$example.log"
    case "$line" in
      gpu:*)
        gpu="$line"
        break
        ;;
    esac
  done
  [ -n "$gpu" ] || die "no gpu line"
  echo "$example: $gpu"
  drive
  picture
  request '"cmd":"quit"'
  exec 3>&- 4<&-
  wait "$app" || die "exit status $?"
  app=
  echo "$example: ok"
}

run() {
  failed=0
  for example in $EXAMPLES; do
    if ! (smoke); then
      failed=1
      cat "$out/$example.err" >&2
    fi
  done
  # The driver builds testhost itself, with the same features.
  if KIRA_POC_HOST=inprocess KIRA_POC_CARGO_FEATURES="$features" \
    bun test "$root/specs/grid-copy.spec.ts" >"$out/testhost.txt" 2>&1; then
    echo "testhost: grid-copy.spec.ts ok"
  else
    failed=1
    echo "testhost: grid-copy.spec.ts failed"
  fi
  cat "$out/testhost.txt"
  return "$failed"
}

case "${1:-}" in
  build) build ;;
  run) run ;;
  *)
    echo "usage: macos-smoke.sh build|run" >&2
    exit 2
    ;;
esac
