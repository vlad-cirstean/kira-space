#!/bin/sh
# Every var(--prefix-...) reference in a layer's source tree must resolve to a definition in that layer's definition files.
# A grep-and-comm guard (stylelint is not in the toolchain). Blind spot: a var() with a fallback (var(--x, red)) is
# legitimate and skipped by construction (the pattern matches only a var() whose closing paren directly follows the
# property name).
#
# The --kui-* layer is gone, so the kui- pass below is a zero-use guard: any --kui- reference anywhere is a regression.
set -e

cd "$(dirname "$0")/.."

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
STATUS=0

check_layer() {
  prefix="$1"
  src="$2"
  defs_files="$3"
  out="$TMP/$4"

  grep -rhoE --include='*.vue' --include='*.css' -- "var\(--${prefix}[a-zA-Z0-9-]+\)" $src |
    sed -E "s/^var\((--${prefix}[a-zA-Z0-9-]+)\)\$/\1/" | sort -u >"$out.used"

  grep -hoE -- "--${prefix}[a-zA-Z0-9-]+:" $defs_files |
    sed -E 's/:$//' | sort -u >"$out.defined"

  missing=$(comm -23 "$out.used" "$out.defined")

  if [ -n "$missing" ]; then
    echo "check-tokens: undefined --${prefix}* custom properties referenced in $src:" >&2
    echo "$missing" >&2
    STATUS=1
    return
  fi

  echo "check-tokens: every --${prefix}* reference in $src resolves to a real definition."
}

SPACE_SRC=apps/kira-space/frontend/src
THEME_SRC=packages/theme/src
WORKBENCH_SRC=packages/workbench/src
GIT_UI_SRC=packages/git-ui/src
DOCKER_UI_SRC=packages/docker-ui/src

# tokens.css/base.css/primitives.css live in packages/theme/src, shared by both apps: definitions are read from there.
# Usage scans both apps' src (kira-space is a real --kira-* consumer) plus packages/theme/src, whose components/primitives
# reference the same tokens, and packages/workbench/src (ContextMenu.vue/AppTooltip.vue/ConfirmDialog.vue).
check_layer 'kira-' "$SPACE_SRC $THEME_SRC $WORKBENCH_SRC $DOCKER_UI_SRC $GIT_UI_SRC" \
  "$THEME_SRC/tokens.css $THEME_SRC/base.css $THEME_SRC/primitives.css $GIT_UI_SRC/theme/git.css" kira

kui_hits=$(grep -rnE --include='*.vue' --include='*.css' --include='*.ts' \
  -- '--kui-' packages/git-ui/src packages/theme/src packages/workbench/src || true)
if [ -n "$kui_hits" ]; then
  echo "check-tokens: --kui-* is retired (P131 Part 3 §6.5) but still referenced:" >&2
  echo "$kui_hits" >&2
  STATUS=1
else
  echo "check-tokens: no --kui-* reference anywhere."
fi

exit $STATUS
