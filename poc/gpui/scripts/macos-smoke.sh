#!/bin/bash
# Builds the examples, then starts each on the session's own display through its automation hook
# (harness/src/hook.rs), checks its marks, clicks and types once and takes a picture.
# Usage: scripts/macos-smoke.sh build|run
# Env: SMOKE_OUT (logs and pictures, /tmp/gpui-smoke), SMOKE_FEATURES (cargo features for every
# build), CARGO_TARGET_DIR (/tmp/gpui-target).
# Bash 3.2, the macOS system shell.
set -u

EXAMPLES="hello grid editor"

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)" || exit 1
target="${CARGO_TARGET_DIR:-/tmp/gpui-target}"
out="${SMOKE_OUT:-/tmp/gpui-smoke}"
features="${SMOKE_FEATURES:-}"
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
  for example in $EXAMPLES; do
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
  return "$failed"
}

# Sends one command, leaves the answer's `result` in $result.
request() {
  id=$((id + 1))
  printf '{"id":%d,%s}\n' "$id" "$1" >&3 || die "cannot write to the example"
  while IFS= read -r -t 60 line <&4; do
    printf '%s\n' "$line" >>"$out/$example.log"
    case "$line" in
      '{'*) ;;
      *) continue ;;
    esac
    [ "$(printf '%s' "$line" | jq -r .id)" = "$id" ] || continue
    error=$(printf '%s' "$line" | jq -r '.error // empty')
    [ -z "$error" ] || die "$1: $error"
    result=$(printf '%s' "$line" | jq -c .result)
    return
  done
  die "no answer to $1"
}

# Leaves the node in $result.
expect_node() {
  request "\"cmd\":\"find\",\"node\":\"$1\""
  [ "$result" != null ] || die "no mark $1"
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
  expect_node "$1"
  x=$(printf '%s' "$result" | jq '.x + .w / 2')
  y=$(printf '%s' "$result" | jq '.y + .h / 2')
  click_at "$x" "$y" "${2:-1}"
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
      expect_node grid-status
      click_node grid-cell:0:id
      click_node grid-cell:0:hash 2
      expect_node cell-editor
      request '"cmd":"text","text":"abc"'
      request '"cmd":"key","key":"enter"'
      expect_node grid-cell:0:hash
      text=$(printf '%s' "$result" | jq -r .text)
      [ "$text" = abc ] || die "typed abc, cell shows $text"
      ;;
    editor)
      click_node editor
      request '"cmd":"text","text":"abc"'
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
    *) set -- ;;
  esac
  KIRA_POC_HOOK=1 "$target/debug/$example" ${1+"$@"} <"$pipes/in" >"$pipes/out" 2>"$out/$example.err" &
  app=$!
  exec 3>"$pipes/in" 4<"$pipes/out"
  id=0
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
