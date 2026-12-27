#!/bin/sh
# Builds one example, runs it under Xvfb on lavapipe (software Vulkan) and writes shots/<name>.png.
# Usage: scripts/run-headless.sh <example> [shot name] [-- example args]
#        scripts/run-headless.sh --serve <example> [-- example args]
# --serve builds, starts Xvfb and runs the example with the automation hook on (KIRA_POC_HOOK=1),
# stdin and stdout attached to the caller; the hook protocol is in harness/src/hook.rs.
# Env: SCALE (2), SETTLE seconds after first paint (0.5), KIRA_CARGO_TARGET (see scripts/cargo.sh),
# WM (window manager command, off by default), KIRA_POC_WINDOW (WxH in CSS px).
set -eu

capture() {
  bin="$1" out="$2"
  shift 2
  tmp="$(mktemp -d)"
  wm=
  # Without a window manager X never marks the window active, so selections and carets stay hidden.
  if [ -n "${WM:-}" ]; then
    "$WM" >/dev/null 2>&1 &
    wm=$!
    sleep 1
  fi
  "$bin" "$@" >"$tmp/log" 2>&1 &
  app=$!
  trap 'kill "$app" $wm 2>/dev/null || true; rm -rf "$tmp"' EXIT
  fail() {
    echo "run-headless: $1" >&2
    cat "$tmp/log" >&2
    exit 1
  }
  # The bare X root is one colour, so more than two colours means the window painted text.
  tries=0
  until import -silent -window root "$tmp/raw.png" 2>/dev/null && [ "$(identify -format %k "$tmp/raw.png")" -gt 2 ]; do
    kill -0 "$app" 2>/dev/null || fail "example exited before painting"
    tries=$((tries + 1))
    [ "$tries" -lt 300 ] || fail "no paint after 300 polls"
    sleep 0.1
  done
  sleep "${SETTLE:-0.5}"
  kill -0 "$app" 2>/dev/null || fail "example exited after painting"
  # Without a Vulkan driver GPUI falls back to GL silently.
  grep -q 'driver=llvmpipe' "$tmp/log" || fail "not on lavapipe; install mesa-vulkan-drivers"
  import -silent -window root "$tmp/raw.png"
  convert "$tmp/raw.png" -trim +repage "$out"
  grep '^gpu:' "$tmp/log"
  identify -format '%f %wx%h %b\n' "$out"
}

if [ "${1:-}" = --capture ]; then
  shift
  capture "$@"
  exit
fi

serve=
if [ "${1:-}" = --serve ]; then
  serve=1
  shift
fi
[ $# -ge 1 ] || {
  sed -n '3,4p' "$0" >&2
  exit 2
}
example="$1"
name="$1"
shift
if [ $# -gt 0 ] && [ "$1" != -- ]; then
  name="$1"
  shift
fi
[ "${1:-}" != -- ] || shift

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/usr/share/vulkan/icd.d/lvp_icd.json}"
export GPUI_X11_SCALE_FACTOR="${SCALE:-2}"
cd "$root"
# `@0.0.0`: a bare `-p windows` also matches the `windows` crate in the lock.
# The test host is named too, so that both build their dependencies with one feature set.
cargo="$root/../../scripts/cargo.sh"
sh "$cargo" build --locked -p "$example@0.0.0" -p kira-testhost@0.0.0 >&2
bin="$(sh "$cargo" target-dir)/debug/$example"
if [ -n "$serve" ]; then
  # xvfb-run backgrounds its command, which takes away stdin; Xvfb is started by hand instead.
  tmp="$(mktemp -d)"
  Xvfb -displayfd 3 -screen 0 2560x1600x24 3>"$tmp/display" >/dev/null 2>&1 &
  xvfb=$!
  trap 'kill "$xvfb" 2>/dev/null || true; rm -rf "$tmp"' EXIT
  tries=0
  until [ -s "$tmp/display" ]; do
    kill -0 "$xvfb" 2>/dev/null || { echo "run-headless: Xvfb failed" >&2; exit 1; }
    tries=$((tries + 1))
    [ "$tries" -lt 100 ] || { echo "run-headless: Xvfb not ready" >&2; exit 1; }
    sleep 0.1
  done
  DISPLAY=":$(cat "$tmp/display")" KIRA_POC_HOOK=1 "$bin" "$@"
  exit
fi
mkdir -p shots
exec xvfb-run -a -s '-screen 0 2560x1600x24' sh "$root/scripts/run-headless.sh" --capture \
  "$bin" "$root/shots/$name.png" "$@"
