#!/bin/sh
# Every var(--prefix-...) in a layer's source must resolve to a definition in that layer's
# definition files. Grep-and-comm guard; no stylelint here.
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
# A missing scan root scans nothing, which passes every rule.
for root in "$SPACE_SRC" "$THEME_SRC" "$WORKBENCH_SRC" "$GIT_UI_SRC" "$DOCKER_UI_SRC" apps/kira-space-gpui; do
  [ -d "$root" ] || { echo "check-tokens: scan root $root is missing" >&2; exit 1; }
done

# tokens.css/base.css/primitives.css live in packages/theme/src, shared by both apps: definitions
# are read from there.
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

# GPUI app: colour and opacity come from kira-ui's tokens. kira-ui owns the constructors; the
# harness, examples and vendored crates are outside the app. A method without arguments
# (`colour.hsla()`) reads a token and makes no colour.
rs_hits=$(git ls-files -z -- 'apps/kira-space-gpui/*.rs' |
  xargs -0 grep -nE -- '(^|[^.[:alnum:]_])(rgb|rgba|hsl|hsla)\(|\.(rgb|rgba|hsl|hsla)\(([^)]|$)|\b(Hsla|Rgba) \{|gpui::(red|green|blue|yellow|white|black|transparent_black|transparent_white)\(\)|\.opacity\(|"#[0-9a-fA-F]{3,8}"|0x[0-9a-fA-F]{6,8}' 2>/dev/null |
  grep -vE '^apps/kira-space-gpui/(crates/kira-ui/|harness/|examples/|vendor/|crates/kira-testhost/src/views/)' |
  grep -vE '^[^:]+:[0-9]+:\s*//' || true)
if [ -n "$rs_hits" ]; then
  echo "check-tokens: colour or opacity literal outside kira-ui (use kira_ui::tokens, kira_ui::faded):" >&2
  echo "$rs_hits" >&2
  STATUS=1
else
  echo "check-tokens: no colour or opacity literal in the GPUI app outside kira-ui."
fi

exit $STATUS
