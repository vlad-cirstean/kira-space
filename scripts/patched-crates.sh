#!/bin/sh
# patched-crates.sh: expands the published crates listed in apps/kira-space-gpui/patches/crates.txt,
# patched, into vendor/<crate>-<digest>/ (git-ignored).
# Usage: scripts/patched-crates.sh                expand what is missing (scripts/cargo.sh calls it)
#        scripts/patched-crates.sh verify         fail on a hand-edited expanded tree
#        scripts/patched-crates.sh edit <crate>   a git repo with one commit per patch
#        scripts/patched-crates.sh save <crate>   rewrite the patch files from that repo, then pin
#        scripts/patched-crates.sh pin            write the digests into Cargo.toml
# The digest is in the path because worktrees share one cargo target dir, where two contents at one
# relative path of a non-member crate would share an artefact.
set -eu

# A hook in a linked worktree exports these; they would answer for the main checkout.
unset GIT_DIR GIT_INDEX_FILE GIT_WORK_TREE

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"

APP="$ROOT_DIR/apps/kira-space-gpui"
PATCHES="$APP/patches"
CRATES="$PATCHES/crates.txt"
MANIFEST="$APP/Cargo.toml"
VENDOR="$APP/vendor"
ARCHIVES="$ROOT_DIR/.tools/crates"
REPOS="$ROOT_DIR/.tools/patched-crates"
SELF="sh scripts/patched-crates.sh"

tmp=""
trap '[ -z "$tmp" ] || rm -rf "$tmp"' EXIT
trap 'exit 130' INT TERM

die() {
  echo "patched-crates: $*" >&2
  exit 1
}

# crate <name>: sets name, version and sha from its crates.txt line.
crate() {
  _line="$(grep "^$1 " "$CRATES")" || die "no crate '$1' in $CRATES"
  # shellcheck disable=SC2086
  set -- $_line
  name="$1" version="$2" sha="$3"
}

crate_names() {
  awk '!/^#/ && NF { print $1 }' "$CRATES"
}

# digest: of the current crate, over its crates.txt line and its patches in apply order.
digest() {
  _sum="$(mktemp)"
  {
    echo "$name $version $sha"
    for _p in "$PATCHES/$name"/*.patch; do
      [ ! -f "$_p" ] || cat "$_p"
    done
  } >"$_sum"
  sha256_file "$_sum" | cut -c1-12
  rm -f "$_sum"
}

# fetch: sets archive to the current crate's checked download.
fetch() {
  require_cmd curl "install it, then re-run"
  archive="$ARCHIVES/$name-$version.crate"
  if [ ! -f "$archive" ]; then
    mkdir -p "$ARCHIVES"
    echo "patched-crates: downloading $name $version" >&2
    if ! retry 3 300 curl -fsSL -o "$archive.$$" "https://static.crates.io/crates/$name/$name-$version.crate"; then
      rm -f "$archive.$$"
      die "download of $name $version failed; connect to static.crates.io, or put $name-$version.crate into $ARCHIVES, then re-run"
    fi
    mv "$archive.$$" "$archive"
  fi
  _actual="$(sha256_file "$archive")"
  if [ "$_actual" != "$sha" ]; then
    rm -f "$archive"
    die "SHA-256 mismatch for $name-$version.crate (expected $sha, got $_actual); the file is deleted, re-run to download it again"
  fi
}

# unpack <dir>: the published sources of the current crate in <dir>/<name>-<version>.
unpack() {
  fetch
  tar -xzf "$archive" -C "$1"
}

# expand <dir>: unpack plus every patch. git apply takes no fuzz and behaves the same everywhere,
# unlike patch.
expand() {
  unpack "$1"
  for _p in "$PATCHES/$name"/*.patch; do
    [ -f "$_p" ] || continue
    # The ceiling hides this repository from git, which would else skip the paths.
    (cd "$1/$name-$version" && GIT_CEILING_DIRECTORIES="$VENDOR" git -c core.autocrlf=false apply --whitespace=nowarn "$_p") ||
      die "${_p#"$ROOT_DIR"/} does not apply to $name $version; fix it with '$SELF edit $name'"
  done
}

new_tmp() {
  mkdir -p "$VENDOR"
  # The physical path: git compares its ceiling against it.
  VENDOR="$(CDPATH= cd -- "$VENDOR" && pwd -P)"
  tmp="$(mktemp -d "$VENDOR/.tmp.XXXXXX")"
}

drop_tmp() {
  rm -rf "$tmp"
  tmp=""
}

# ensure: the current crate's expanded tree exists and Cargo.toml names it.
ensure() {
  _digest="$(digest)"
  grep -qF "$name = { path = \"vendor/$name-$_digest\" }" "$MANIFEST" ||
    die "Cargo.toml does not name vendor/$name-$_digest, the digest of the current patches; run '$SELF pin' and commit it with the patches"
  _dir="$VENDOR/$name-$_digest"
  [ ! -d "$_dir" ] || return 0
  new_tmp
  expand "$tmp"
  # Cargo compares the mtimes of path packages: a fresh one would rebuild them over a restored
  # target dir. A fixed one is safe, the content's digest being in the path.
  find "$tmp/$name-$version" -exec touch -t 200001010000 {} +
  # Another call may have expanded it meanwhile; mv then puts this copy inside, to be dropped.
  if [ ! -d "$_dir" ]; then
    mv "$tmp/$name-$version" "$_dir"
    rm -rf "${_dir:?}/$name-$version"
  fi
  drop_tmp
  echo "patched-crates: expanded $name $version into vendor/$name-$_digest" >&2
}

verify() {
  for _n in $(crate_names); do
    crate "$_n"
    ensure
    _dir="$VENDOR/$name-$(digest)"
    new_tmp
    expand "$tmp"
    diff -r "$tmp/$name-$version" "$_dir" >&2 ||
      die "$_dir differs from its patches; expanded sources are never edited: remove $APP/vendor, and make the change with '$SELF edit $name'"
    drop_tmp
  done
}

repo_git() {
  GIT_AUTHOR_NAME=kira GIT_AUTHOR_EMAIL=kira@localhost \
    GIT_COMMITTER_NAME=kira GIT_COMMITTER_EMAIL=kira@localhost \
    git -C "$repo" -c core.hooksPath=/dev/null -c commit.gpgsign=false -c tag.gpgsign=false \
    -c core.autocrlf=false "$@"
}

edit() {
  require_cmd git "install it, then re-run"
  crate "$1"
  repo="$REPOS/$name"
  if [ -d "$repo" ]; then
    # `saved` marks the last commit that the patch files hold.
    [ -z "$(repo_git status --porcelain)" ] &&
      [ "$(repo_git rev-parse HEAD)" = "$(repo_git rev-parse -q --verify 'saved^{commit}')" ] ||
      die "$repo holds changes that are not saved; run '$SELF save $name', or remove that directory to drop them"
    rm -rf "$repo"
  fi
  mkdir -p "$REPOS"
  new_tmp
  unpack "$tmp"
  mv "$tmp/$name-$version" "$repo"
  drop_tmp
  git init -q "$repo"
  repo_git config user.name kira
  repo_git config user.email kira@localhost
  repo_git config core.autocrlf false
  repo_git config commit.gpgsign false
  repo_git add -A -f
  repo_git commit -qm "upstream $name $version"
  repo_git tag upstream
  for _p in "$PATCHES/$name"/*.patch; do
    [ -f "$_p" ] || continue
    repo_git am -q -k --whitespace=nowarn "$_p" ||
      die "${_p#"$ROOT_DIR"/} does not apply; resolve it in $repo, 'git am --continue', apply the later patches, then '$SELF save $name'"
  done
  repo_git tag saved
  echo "patched-crates: edit $repo, commit, then '$SELF save $name'" >&2
}

save() {
  crate "$1"
  repo="$REPOS/$name"
  [ -d "$repo" ] || die "no edit repo for $name; run '$SELF edit $name'"
  [ -z "$(repo_git status --porcelain)" ] || die "$repo has uncommitted changes; commit them first"
  [ ! -d "$repo/.git/rebase-merge" ] && [ ! -d "$repo/.git/rebase-apply" ] ||
    die "$repo is in the middle of a rebase or am; finish it first"
  mkdir -p "$PATCHES/$name"
  rm -f "$PATCHES/$name"/*.patch
  repo_git -c diff.noprefix=false -c diff.mnemonicprefix=false -c diff.algorithm=myers format-patch -q \
    --no-signature --zero-commit --no-stat -N -k --full-index --no-renames --no-ext-diff \
    -o "$PATCHES/$name" upstream..HEAD
  for _p in "$PATCHES/$name"/*.patch; do
    [ -f "$_p" ] || continue
    sed '1,/^$/s/^From: .*/From: kira <kira@localhost>/' "$_p" >"$_p.$$"
    mv "$_p.$$" "$_p"
  done
  repo_git tag -f saved >/dev/null
  pin
}

pin() {
  for _n in $(crate_names); do
    crate "$_n"
    grep -q "^$name = { path = " "$MANIFEST" || die "Cargo.toml has no [patch.crates-io] path line for $name"
    sed "s|^$name = { path = \"vendor/[^\"]*\" }|$name = { path = \"vendor/$name-$(digest)\" }|" "$MANIFEST" >"$MANIFEST.$$"
    mv "$MANIFEST.$$" "$MANIFEST"
  done
}

case "${1:-}" in
  "")
    for n in $(crate_names); do
      crate "$n"
      ensure
    done
    ;;
  verify) verify ;;
  edit) edit "${2:?usage: $SELF edit <crate>}" ;;
  save) save "${2:?usage: $SELF save <crate>}" ;;
  pin) pin ;;
  *) die "unknown command '$1' (verify, edit <crate>, save <crate>, pin)" ;;
esac
