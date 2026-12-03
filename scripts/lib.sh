# lib.sh: sourced by every other script here, never executed.
ROOT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"

# require_cmd <command> <install hint>
require_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "$(basename -- "$0"): '$1' not found — $2" >&2
    exit 1
  fi
}

# Puts the Go toolchain's install bin dir on PATH for the rest of this process, so a `go install`ed
# CLI (wails3) is callable without depending on the invoking shell's own profile.
ensure_gopath_on_path() {
  _gopath_bin="$(go env GOPATH)/bin"
  case ":$PATH:" in
    *":$_gopath_bin:"*) ;;
    *) PATH="$PATH:$_gopath_bin" ;;
  esac
  export PATH
}

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$1" | awk '{print $1}'
  else
    echo "$(basename -- "$0"): neither sha256sum nor shasum found — install one, then re-run" >&2
    exit 1
  fi
}

# The github.com/wailsapp/wails/v3 version go.mod pins.
pinned_wails_version() {
  grep -m1 'github.com/wailsapp/wails/v3 ' "$ROOT_DIR/go.mod" | awk '{print $2}'
}

# go.mod's own `go` directive (e.g. "1.27.0"), the toolchain `wails3` must be built with:
# `GOTOOLCHAIN=auto go install` picks the toolchain from the *target module's* own directive, not
# this repo's, so an unpinned install silently degrades the bindings generator's type-checker.
go_directive() {
  awk '/^go /{print $2; exit}' "$ROOT_DIR/go.mod"
}

# Mirror mode pulls mirror.gcr.io/<path> (docs/DEV_ENVIRONMENT.md: Docker Hub blob CDN is blocked in
# the sandbox) and re-tags it to the plain name; an unnamespaced image lives under library/ there.
pull_images() {
  _label="$1"
  _mirror="$2"
  shift 2
  [ $# -gt 0 ] || return 0
  _dir="$(mktemp -d)"
  _n=0
  for _img in "$@"; do
    _n=$((_n + 1))
    (
      if [ "$_mirror" = "1" ]; then
        case "$_img" in
          */*) _src="mirror.gcr.io/$_img" ;;
          *) _src="mirror.gcr.io/library/$_img" ;;
        esac
        retry 3 300 docker pull -q "$_src" >/dev/null 2>"$_dir/$_n.err" && docker tag "$_src" "$_img" 2>>"$_dir/$_n.err"
      else
        retry 3 300 docker pull -q "$_img" >/dev/null 2>"$_dir/$_n.err"
      fi
    ) &
    echo "$! $_img" >>"$_dir/pids"
  done
  _failed=0
  while read -r _pid _img; do
    if wait "$_pid"; then
      echo "$_label: pulled $_img"
    else
      echo "$_label: FAILED to pull $_img" >&2
      _failed=1
    fi
  done <"$_dir/pids"
  rm -rf "$_dir"
  return "$_failed"
}

# <seconds> > 0 bounds each attempt with timeout(1) where it exists (CI's Linux runners); 0, or no
# timeout(1) (stock macOS), runs unbounded and leaves the bound to the CI step.
retry() {
  _retry_max="$1"
  _retry_secs="$2"
  shift 2
  _retry_n=1
  while :; do
    if [ "$_retry_secs" -gt 0 ] && command -v timeout >/dev/null 2>&1; then
      timeout --kill-after=10 "$_retry_secs" "$@" && return 0 || _retry_rc=$?
    else
      "$@" && return 0 || _retry_rc=$?
    fi
    [ "$_retry_n" -lt "$_retry_max" ] || return "$_retry_rc"
    echo "retry: attempt $_retry_n/$_retry_max of '$*' failed (exit $_retry_rc); retrying in $((_retry_n * 10))s" >&2
    sleep $((_retry_n * 10))
    _retry_n=$((_retry_n + 1))
  done
}
