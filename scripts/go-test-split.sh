#!/bin/sh
# go-test-split.sh: splits `go test ./...` into groups and shards for CI (pr.yml go jobs).
#
#   go-test-split.sh <containers|rest|flows>[/<shard>] [go test args...]
#   go-test-split.sh --each <group> [go test args...]  every shard in turn, fails if any did
#   go-test-split.sh --list <group>[/<shard>]  packages, one per line (slice note on stderr)
#   go-test-split.sh --check                   table sanity, needs go and the module
#
# Bare group = whole group, no slicing (bun run test:go:*, cache-warm.yml). A package matching no
# named shard lands in its group's `other` shard.
#
# The `flows` group runs on the Rust backend, where listed tests fail: CI runs it through
# `flows:compare pending`, never through a plain `go test`. `containers` and `rest` leave it out.
#
# `containers/adapters` is what test-matrix.sh runs with KIRA_TEST_MATRIX=1, so CI runs only
# `containers/other`. --check keeps the two lists equal.
#
# A new package that starts containers must match the containers group (GROUP_PATTERN), or its
# fixtures pull from Docker Hub in the `rest` job.
set -eu

GROUP_PATTERN='/internal/adapters/|/internal/ipcfixture'
FLOWS_PATTERN='/internal/flows/|/internal/flowharness/wireapp$'

# Row: group;shard;pattern (ERE on import path, empty = remainder);slice k/n. The first match owns a
# package.
TABLE='containers;adapters;/internal/adapters/(postgres|mysqlfamily|clickhouse|mongo|redis|kafka|sqs|s3|sqlite)$;
containers;other;;
rest;other;;
flows;containers;/internal/flows/(dockerflow|dbflow|dbmcpflow)$;
flows;adeflow;/internal/flows/adeflow$;
flows;other;;'

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
ROOT_DIR="$(CDPATH= cd -- "$SCRIPT_DIR/.." && pwd)"

usage() {
  echo "usage: go-test-split.sh <containers|rest|flows>[/<shard>] [go test args...]" >&2
  echo "       go-test-split.sh --each <group> [go test args...]" >&2
  echo "       go-test-split.sh --list <group>[/<shard>] | --check" >&2
  exit 2
}

# row <group> <shard>: the table line, empty if none.
row() {
  printf '%s\n' "$TABLE" | awk -F';' -v g="$1" -v s="$2" '$1 == g && $2 == s'
}

# field <group> <shard> <n>
field() {
  row "$1" "$2" | awk -F';' -v n="$3" '{print $n}'
}

group_ok() {
  case "$1" in containers | rest | flows) ;; *) usage ;; esac
}

split_target() {
  GROUP="${1%%/*}"
  SHARD=""
  case "$1" in */*) SHARD="${1#*/}" ;; esac
  group_ok "$GROUP"
  if [ -n "$SHARD" ] && [ -z "$(row "$GROUP" "$SHARD")" ]; then
    echo "go-test-split: unknown shard '$SHARD' in group '$GROUP'" >&2
    usage
  fi
}

group_pkgs() {
  case "$1" in
    flows) go list ./... | grep -E "$FLOWS_PATTERN" || true ;;
    containers) go list ./... | grep -vE "$FLOWS_PATTERN" | grep -E "$GROUP_PATTERN" || true ;;
    rest) go list ./... | grep -vE "$FLOWS_PATTERN" | grep -vE "$GROUP_PATTERN" || true ;;
  esac
}

shard_pkgs() {
  _pat="$(field "$1" "$2" 3)"
  if [ -n "$_pat" ]; then
    _out="$(group_pkgs "$1" | grep -E "$_pat" || true)"
    _earlier="$(printf '%s\n' "$TABLE" | awk -F';' -v g="$1" -v s="$2" '
      $1 == g { if ($2 == s) exit; if ($3 != "") print $3 }')"
  else
    _out="$(group_pkgs "$1")"
    _earlier="$(printf '%s\n' "$TABLE" | awk -F';' -v g="$1" '$1 == g && $3 != "" {print $3}' | sort -u)"
  fi
  for _p in $_earlier; do
    [ "$_p" = "$_pat" ] || _out="$(printf '%s\n' "$_out" | grep -vE "$_p" || true)"
  done
  printf '%s\n' "$_out" | sed '/^$/d'
}

slice_tests() {
  _k="${2%/*}"
  _n="${2#*/}"
  _raw="$(go test -list '.' "$1")" || {
    echo "go-test-split: go test -list failed for $1" >&2
    return 1
  }
  printf '%s\n' "$_raw" | grep -E '^(Test|Fuzz|Example)' | sort | awk -v k="$_k" -v n="$_n" '(NR - 1) % n == k - 1'
}

slice_regex() {
  printf '^(%s)$' "$(printf '%s\n' "$1" | paste -sd'|' -)"
}

check() {
  _fail=0
  for _g in containers rest flows; do
    for _s in $(printf '%s\n' "$TABLE" | awk -F';' -v g="$_g" '$1 == g && $3 != "" {print $2}'); do
      if [ -z "$(shard_pkgs "$_g" "$_s")" ]; then
        echo "go-test-split: shard $_g/$_s matches no package (stale table)" >&2
        _fail=1
      fi
    done
  done
  _union="$( (group_pkgs containers; group_pkgs rest; group_pkgs flows) | sort)"
  if [ "$_union" != "$(go list ./... | sort)" ] || [ -n "$(printf '%s\n' "$_union" | uniq -d)" ]; then
    echo "go-test-split: containers, rest and flows are not a partition of go list ./..." >&2
    _fail=1
  fi
  # Every shard package runs exactly once per group.
  for _g in containers rest flows; do
    _got="$(for _s in $(shard_names "$_g"); do shard_pkgs "$_g" "$_s"; done | sort -u)"
    if [ "$_got" != "$(group_pkgs "$_g" | sort)" ]; then
      echo "go-test-split: shards of $_g do not cover the group exactly" >&2
      _fail=1
    fi
  done
  _matrix="$(sh "$SCRIPT_DIR/test-matrix.sh" --print-packages)"
  # $_matrix is deliberately word-split into package patterns.
  # shellcheck disable=SC2086
  _matrix="$(cd "$ROOT_DIR" && go list $_matrix | sort)"
  if [ "$_matrix" != "$(shard_pkgs containers adapters | sort)" ]; then
    echo "go-test-split: containers/adapters and test-matrix.sh do not list the same packages" >&2
    _fail=1
  fi
  [ "$_fail" = 0 ] && echo "go-test-split: ok"
  return "$_fail"
}

shard_names() {
  printf '%s\n' "$TABLE" | awk -F';' -v g="$1" '$1 == g {print $2}'
}

case "${1:-}" in
  --each)
    [ "$#" -ge 2 ] || usage
    group_ok "$2"
    _g="$2"
    shift 2
    _fail=0
    for _s in $(shard_names "$_g"); do
      echo "=== go-test-split: $_g/$_s ==="
      sh "$SCRIPT_DIR/go-test-split.sh" "$_g/$_s" "$@" || _fail=1
    done
    exit "$_fail"
    ;;
  --list)
    [ "$#" -eq 2 ] || usage
    split_target "$2"
    if [ -n "$SHARD" ]; then
      _pkgs="$(shard_pkgs "$GROUP" "$SHARD")"
      _slice="$(field "$GROUP" "$SHARD" 4)"
      printf '%s\n' "$_pkgs"
      if [ -n "$_slice" ]; then
        _st="$(slice_tests "$_pkgs" "$_slice")" || exit 1
        echo "slice $_slice: $(printf '%s\n' "$_st" | sed '/^$/d' | wc -l | tr -d ' ') tests" >&2
      fi
    else
      group_pkgs "$GROUP"
    fi
    exit 0
    ;;
  --check)
    check
    exit $?
    ;;
  "" | -*) usage ;;
esac

split_target "$1"
shift

if [ "$GROUP" = containers ]; then
  echo "go-test-split: docker kernel $(docker info --format '{{.KernelVersion}}' 2>/dev/null || echo unknown)"
fi

if [ -z "$SHARD" ]; then
  PKGS="$(group_pkgs "$GROUP")"
else
  PKGS="$(shard_pkgs "$GROUP" "$SHARD")"
fi
if [ -z "$PKGS" ]; then
  echo "go-test-split: $GROUP${SHARD:+/$SHARD} matches no package" >&2
  exit 1
fi

SLICE=""
[ -z "$SHARD" ] || SLICE="$(field "$GROUP" "$SHARD" 4)"
if [ -n "$SLICE" ]; then
  for _a in "$@"; do
    case "$_a" in
      -run | -run=* | --run | --run=* | -list | -list=* | --list | --list=* | -exec | -exec=* | --exec | --exec=*)
        echo "go-test-split: slice shard $GROUP/$SHARD refuses $_a (it would break or fake the slice)" >&2
        exit 2
        ;;
    esac
  done
  TESTS="$(slice_tests "$PKGS" "$SLICE")" || exit 1
  if [ -z "$TESTS" ]; then
    echo "go-test-split: slice $SLICE of $PKGS has no tests" >&2
    exit 1
  fi
  echo "go-test-split: $GROUP/$SHARD runs slice $SLICE ($(printf '%s\n' "$TESTS" | wc -l | tr -d ' ') tests)"
  exec go test "$@" -run "$(slice_regex "$TESTS")" "$PKGS"
fi

# $PKGS is deliberately word-split into package paths.
# shellcheck disable=SC2086
exec go test "$@" $PKGS
