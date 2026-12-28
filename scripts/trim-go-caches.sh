#!/bin/sh
# trim-go-caches.sh [--dry-run]: on main, deletes all but the newest two Go build cache entries of
# each OS, whatever their go.sum hash. Key shape: .github/actions/setup/action.yml.
# Needs gh, GH_TOKEN (actions: write), GH_REPO. Exit: 0 done, 1 an API call failed, 2 usage.
set -eu

REF=refs/heads/main
DRY_RUN=0
case "${1:-}" in
  '') ;;
  --dry-run) DRY_RUN=1 ;;
  *) echo "usage: $0 [--dry-run]" >&2; exit 2 ;;
esac
: "${GH_REPO:?GH_REPO not set}"

# Rows: action, id, MB, key. A key of another shape is reported, never deleted.
PLAN="$(gh api "repos/$GH_REPO/actions/caches?key=gobuild-&ref=$REF&sort=created_at&direction=desc&per_page=100" --jq '
  [.actions_caches[] | select(.ref == "'"$REF"'" and (.key | startswith("gobuild-")))
    | . + ((.key | capture("^gobuild-(?<group>[A-Za-z]+-[a-z0-9-]+)-[0-9a-f]{64}-[0-9a-f]{40}$")) // {group: null})]
  | group_by(.group)[] | sort_by([.created_at, .id]) | reverse | to_entries[]
  | [(if .value.group == null then "skip" elif .key < 2 then "keep" else "delete" end),
     .value.id, (.value.size_in_bytes / 1000000 | floor), .value.key] | @tsv')" || {
  echo "::warning::trim-go-caches: could not list the caches; nothing deleted" >&2
  exit 1
}
[ -n "$PLAN" ] || { echo "no Go build cache entry on main"; exit 0; }

FAIL=0
ERR="$(mktemp)"
trap 'rm -f "$ERR"' EXIT
while IFS="$(printf '\t')" read -r ACTION ID MB KEY; do
  case "$ACTION" in
    keep) echo "keep $KEY ($MB MB)"; continue ;;
    delete) ;;
    *) echo "::warning::trim-go-caches: unknown key shape, left alone: $KEY"; continue ;;
  esac
  case "$ID" in ''|*[!0-9]*) echo "::warning::trim-go-caches: bad cache id '$ID' for $KEY" >&2; FAIL=1; continue ;; esac
  if [ "$DRY_RUN" = 1 ]; then
    echo "would delete $KEY ($MB MB, id $ID)"
  elif gh api -X DELETE "repos/$GH_REPO/actions/caches/$ID" >/dev/null 2>"$ERR"; then
    echo "deleted $KEY ($MB MB, id $ID)"
  elif grep -q 'HTTP 404' "$ERR"; then
    echo "already gone: $KEY (id $ID)"
  else
    echo "::warning::trim-go-caches: could not delete $KEY: $(tail -n 1 "$ERR")" >&2
    FAIL=1
  fi
done <<PLAN_END
$PLAN
PLAN_END
exit "$FAIL"
