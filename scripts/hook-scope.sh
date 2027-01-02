#!/bin/sh
# hook-scope.sh — shared by .githooks/pre-commit, pre-push and phase-check.sh. Sourced, not run.

# Paths whose change can affect every check.
FULL_RE='(^|/)(package\.json|tsconfig[^/]*\.json|vite[^/]*\.(ts|js|mts)|bun\.lock|bunfig\.toml|biome\.json|\.dependency-cruiser\.json|knip\.json|go\.mod|go\.sum|\.golangci\.yml)$|^(\.githooks|\.github|scripts)/'

# Inputs of the stamped calls of pre-push and phase-check.sh.
NO_NATIVE='\.(go|rs)$|(^|/)(go\.(mod|sum)|Cargo\.(toml|lock))$'
NO_DOCS='^(docs|site)/'
GO_BUNDLES="--ignored apps/kira-space/frontend/dist-mobile"
stamped() { bun scripts/stamped.ts "$@"; }
# shellcheck disable=SC2086
rust_stamped() { stamped rust --skips "$NO_DOCS" --rust --go --installed $GO_BUNDLES -- "sh scripts/rust-check.sh $*"; }

# go_format <file list>: fails on a listed Go file that gofmt, the formatter .golangci.yml declares,
# would change. Reads the working tree.
go_format() {
  _go="$(printf '%s\n' "$1" | grep -E '\.go$' |
    while IFS= read -r _f; do if [ -f "$_f" ]; then echo "$_f"; fi; done)"
  [ -n "$_go" ] || return 0
  _bad="$(printf '%s\n' "$_go" | tr '\n' '\0' | xargs -0 "$(go env GOROOT)/bin/gofmt" -l)" || return 1
  [ -z "$_bad" ] && return 0
  printf 'gofmt: not formatted, run gofmt -w:\n%s\n' "$_bad" >&2
  return 1
}

is_full() {
  printf '%s\n' "$1" | grep -Eq "$FULL_RE"
}

# any <file list> <regex>
any() {
  printf '%s\n' "$1" | grep -Eq "$2"
}

# typecheck_targets <file list>: prints the `typecheck:*` scripts the list touches, or `full` when a
# changed TS/Vue file maps to no single project.
typecheck_targets() {
  if printf '%s\n' "$1" | grep -q '^packages/theme/src/i18n/'; then
    echo full
    return 0
  fi
  _ts="$(printf '%s\n' "$1" | grep -E '\.(ts|mts|vue|js|d\.ts)$' || true)"
  [ -n "$_ts" ] || return 0
  printf '%s\n' "$_ts" | while IFS= read -r _f; do
    case "$_f" in
      apps/kira-space/frontend/*|apps/kira-space/tests/*|apps/kira-space/tsconfig*|apps/kira-space/playwright*) echo "web mobile tests unit" ;;
      apps/kira-space-gpui/*) echo "gpui" ;;
      packages/git-*/*) echo "git" ;;
      site/scripts/*) echo "docs-check" ;;
      site/*) echo "site" ;;
      *) echo "full" ;;
    esac
  done | tr ' ' '\n' | sort -u
}

# rust_targets <file list>: prints `all` or the crates of apps/kira-space-gpui the list touches.
# A crate is named after its directory. The sidecar's Go side counts as its client, kira-backend,
# whose tests run against the program, kira-data.
rust_targets() {
  # A patch changes a dependency of the app's crates.
  if any "$1" '^apps/kira-space-gpui/([^/]+\.(toml|lock)$|patches/)'; then
    echo all
    return 0
  fi
  _rs="$(printf '%s\n' "$1" |
    sed -nE 's#^apps/kira-space-gpui/(crates/[^/]+|harness)/.*#\1#p' | sort -u)"
  for _c in $_rs; do
    # A removed crate has no directory left to name.
    if [ ! -f "apps/kira-space-gpui/$_c/Cargo.toml" ]; then
      echo all
      return 0
    fi
  done
  {
    for _c in $_rs; do basename "$_c"; done
    if any "$1" '^(internal/sidecar|apps/kira-space/cmd/kira-data)/'; then
      echo kira-backend
    fi
    # Read at build time.
    if any "$1" '^packages/theme/src/i18n/en\.json$'; then
      echo kira-messages
      echo kira-i18n
    fi
    # `package.json` and the lockfile pin the icon packages `kira-ui` builds from.
    if any "$1" '^(packages/theme/src/tokens\.css|package\.json|bun\.lock)$'; then
      echo kira-ui
    fi
    # The identity hues are built from it.
    if any "$1" '^packages/theme/src/tokens\.css$'; then
      echo kira-base
    fi
  } | sort -u
}

# rust_check <targets> [option]: `rust-check.sh` on the targets `rust_targets` printed.
rust_check() {
  _t="$1"
  [ "$_t" = all ] && _t=""
  # shellcheck disable=SC2086
  sh scripts/rust-check.sh ${2:-} $_t
}

go_mod_dir() {
  _d="$1"
  while [ "$_d" != "." ] && [ "$_d" != "/" ] && [ ! -f "$_d/go.mod" ]; do
    _d="$(dirname "$_d")"
  done
  echo "$_d"
}

# go_dirs <file list>: package dirs of changed root-module Go files; nested modules excluded, as
# root `golangci-lint` and `go test` reject them. testdata holds no package of the module.
go_dirs() {
  printf '%s\n' "$1" | grep -E '\.go$' | grep -Ev '(^|/)testdata/' | xargs -r -n1 dirname | sort -u | while IFS= read -r _g; do
    [ "$(go_mod_dir "$_g")" = "." ] && echo "./$_g"
  done
}

nested_go_mods() {
  printf '%s\n' "$1" | grep -E '\.go$' | xargs -r -n1 dirname | sort -u | while IFS= read -r _g; do
    _m="$(go_mod_dir "$_g")"
    [ "$_m" = "." ] || echo "$_m"
  done | sort -u
}

# UI specs run a built bundle against mocks, so Go code never reaches them; contract JSON and
# bindings under the app dir select it.
ui_affects() {
  case "$1" in
    go.mod|go.sum|*/go.mod|*/go.sum|.golangci.yml|*/.golangci.yml) return 1 ;;
  esac
  if printf '%s\n' "$1" | grep -Eq "$FULL_RE"; then return 0; fi
  case "$1" in
    *.go|internal/*|apps/*/internal/*|apps/*/tests/claude/*|docs/*|site/*|*.md) return 1 ;;
    *) return 0 ;;
  esac
}
