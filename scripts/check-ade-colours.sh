#!/bin/sh
# `ade` colours are `--kira-*` tokens.
set -e

cd "$(dirname "$0")/.."

ADE=apps/kira-space/frontend/src/ade
# A missing scan root scans nothing, which passes every rule.
for root in "$ADE"; do
  [ -d "$root" ] || { echo "check-ade-colours: scan root $root is missing" >&2; exit 1; }
done
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
export LC_ALL=C

# Both palettes live in tokens.css, so the allowlist is empty.
: >"$TMP/allow.raw"
sort -u "$TMP/allow.raw" >"$TMP/allow"

grep -rnoiE --include='*.vue' --include='*.ts' --include='*.css' -- \
  '#[0-9a-f]{3,8}\b|(rgba?|hsla?|oklch|hwb|lab|lch)\([^)]*\)' "$ADE" |
  sed -E 's/^([^:]*:[0-9]+):(.*)$/\1	\2/' |
  awk -F'\t' '{ v = tolower($2); gsub(/ /, "", v); print $1 "\t" v }' >"$TMP/hits" || true

STATUS=0

awk -F'\t' 'NR == FNR { ok[$0]; next } !($2 in ok) { print $1 ": " $2 }' "$TMP/allow" "$TMP/hits" >"$TMP/bad"
if [ -s "$TMP/bad" ]; then
  echo "check-ade-colours: colour literal outside the kept set (use a --kira-* token or utility):" >&2
  cat "$TMP/bad" >&2
  STATUS=1
fi

cut -f2 "$TMP/hits" | sort -u >"$TMP/used"
comm -13 "$TMP/used" "$TMP/allow" >"$TMP/stale"
if [ -s "$TMP/stale" ]; then
  echo "check-ade-colours: allowlist entry with no hit left (remove it):" >&2
  cat "$TMP/stale" >&2
  STATUS=1
fi

if [ "$STATUS" -eq 0 ]; then
  echo "check-ade-colours: every colour literal under $ADE is in the kept set."
fi
exit "$STATUS"
