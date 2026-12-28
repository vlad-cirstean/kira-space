#!/bin/sh
# On-demand DB adapter min/max version compatibility runner; CI runs it per PR, not `bun run
# test:go`.
set -eu

SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"
cd "$ROOT_DIR"

ONLY=""
EXTREME=""
MIRROR=0
NO_PULL=0
SKIP_PINNED=0

usage() {
  echo "usage: $0 [--only <kind>] [--min|--max] [--mirror] [--no-pull] [--skip-pinned]" >&2
  exit 2
}

while [ $# -gt 0 ]; do
  case "$1" in
    --only) ONLY="$2"; shift 2 ;;
    --min) EXTREME="min"; shift ;;
    --max) EXTREME="max"; shift ;;
    --mirror) MIRROR=1; shift ;;
    --no-pull) NO_PULL=1; shift ;;
    # CI: the normal suite and test-matrix already run these images.
    --skip-pinned) SKIP_PINNED=1; shift ;;
    -h|--help) usage ;;
    *) echo "db-compat: unrecognized argument '$1'" >&2; usage ;;
  esac
done

echo "db-compat: docker kernel $(docker info --format '{{.KernelVersion}}' 2>/dev/null || echo unknown)"

POSTGRES_MIN="postgres:14.24-alpine"
POSTGRES_MAX="postgres:18.6-alpine"
MARIADB_MIN="mariadb:10.11.19"
MARIADB_MAX="mariadb:12.3.3"
MYSQL_MIN="mysql:8.0.46"
MYSQL_MAX="mysql:9.7.2"
CLICKHOUSE_MIN="clickhouse/clickhouse-server:25.3.14"
CLICKHOUSE_MAX="clickhouse/clickhouse-server:26.8.33"
MONGO_MIN="mongo:4.4.30"
MONGO_MAX="mongo:7.0.45"
REDIS_MIN="redis:7.0.15"
REDIS_MAX="redis:8.10.2"
KAFKA_MIN="confluentinc/cp-kafka:7.4.0"
KAFKA_MAX="confluentinc/cp-kafka:8.3.0"
LOCALSTACK_MIN="localstack/localstack:3.8.1"
LOCALSTACK_MAX="localstack/localstack:4.14.0"

MATRIX="
postgres|min|./apps/kira-space/internal/adapters/postgres/...|KIRA_COMPAT_IMAGE_POSTGRES=$POSTGRES_MIN
postgres|max|./apps/kira-space/internal/adapters/postgres/...|KIRA_COMPAT_IMAGE_POSTGRES=$POSTGRES_MAX
mysqlfamily|min|./apps/kira-space/internal/adapters/mysqlfamily/...|KIRA_COMPAT_IMAGE_MARIADB=$MARIADB_MIN KIRA_COMPAT_IMAGE_MYSQL=$MYSQL_MIN
mysqlfamily|max|./apps/kira-space/internal/adapters/mysqlfamily/...|KIRA_COMPAT_IMAGE_MARIADB=$MARIADB_MAX KIRA_COMPAT_IMAGE_MYSQL=$MYSQL_MAX
clickhouse|min|./apps/kira-space/internal/adapters/clickhouse/...|KIRA_COMPAT_IMAGE_CLICKHOUSE=$CLICKHOUSE_MIN
clickhouse|max|./apps/kira-space/internal/adapters/clickhouse/...|KIRA_COMPAT_IMAGE_CLICKHOUSE=$CLICKHOUSE_MAX
mongo|min|./apps/kira-space/internal/adapters/mongo/...|KIRA_COMPAT_IMAGE_MONGO=$MONGO_MIN
mongo|max|./apps/kira-space/internal/adapters/mongo/...|KIRA_COMPAT_IMAGE_MONGO=$MONGO_MAX
redis|min|./apps/kira-space/internal/adapters/redis/...|KIRA_COMPAT_IMAGE_REDIS=$REDIS_MIN
redis|max|./apps/kira-space/internal/adapters/redis/...|KIRA_COMPAT_IMAGE_REDIS=$REDIS_MAX
kafka|min|./apps/kira-space/internal/adapters/kafka/...|KIRA_COMPAT_IMAGE_KAFKA=$KAFKA_MIN
kafka|max|./apps/kira-space/internal/adapters/kafka/...|KIRA_COMPAT_IMAGE_KAFKA=$KAFKA_MAX
sqs|min|./apps/kira-space/internal/adapters/sqs/...|KIRA_COMPAT_IMAGE_LOCALSTACK=$LOCALSTACK_MIN
sqs|max|./apps/kira-space/internal/adapters/sqs/...|KIRA_COMPAT_IMAGE_LOCALSTACK=$LOCALSTACK_MAX
s3|min|./apps/kira-space/internal/adapters/s3/...|KIRA_COMPAT_IMAGE_LOCALSTACK=$LOCALSTACK_MIN
s3|max|./apps/kira-space/internal/adapters/s3/...|KIRA_COMPAT_IMAGE_LOCALSTACK=$LOCALSTACK_MAX
"

FILTERED=""
OLDIFS="$IFS"
IFS='
'
for row in $MATRIX; do
  [ -z "$row" ] && continue
  kind="$(echo "$row" | cut -d'|' -f1)"
  extreme="$(echo "$row" | cut -d'|' -f2)"
  if [ -n "$ONLY" ] && [ "$kind" != "$ONLY" ]; then continue; fi
  if [ -n "$EXTREME" ] && [ "$extreme" != "$EXTREME" ]; then continue; fi
  FILTERED="$FILTERED$row
"
done
IFS="$OLDIFS"

if [ -z "$FILTERED" ]; then
  echo "db-compat: no rows matched --only='$ONLY' --min/--max='$EXTREME'" >&2
  exit 2
fi

# True when each image of the assignments equals its kind's pin.
all_pinned() {
  for _a in $1; do
    _var="${_a%%=*}"
    _kind="$(printf '%s' "${_var#KIRA_COMPAT_IMAGE_}" | tr '[:upper:]' '[:lower:]')"
    # testimages honours the override variable, so it is unset to read the pin.
    _pin="$(unset "$_var" && go run ./apps/kira-space/internal/adapters/testsupport/cmd/testimages "$_kind")" || exit 1
    [ "$_pin" = "${_a#*=}" ] || return 1
  done
}

if [ "$SKIP_PINNED" = "1" ]; then
  KEPT=""
  IFS='
'
  for row in $FILTERED; do
    IFS="$OLDIFS"
    envassign="$(echo "$row" | cut -d'|' -f4)"
    if all_pinned "$envassign"; then
      echo "db-compat: leaving out $(echo "$row" | cut -d'|' -f1) ($(echo "$row" | cut -d'|' -f2)): $envassign is the pinned image"
    else
      KEPT="$KEPT$row
"
    fi
  done
  IFS="$OLDIFS"
  FILTERED="$KEPT"
  if [ -z "$FILTERED" ]; then
    echo "db-compat: every selected row is the pinned image, nothing to run"
    exit 0
  fi
fi

if [ "$NO_PULL" != "1" ]; then
  IMAGES="$(printf '%s' "$FILTERED" | cut -d'|' -f4 | tr ' ' '\n' | cut -d'=' -f2- | sort -u)"
  # shellcheck disable=SC2086
  pull_images db-compat "$MIRROR" $IMAGES || exit 1
fi

RESULTS=""
FAILED=0

# A row takes under a minute; ROW_LIMIT is its `go test -timeout`. DB_COMPAT_DEADLINE (epoch
# seconds, CI) also cuts it to the time left less MARGIN, so the summary prints before the runner
# kills the job. go test kills a binary stuck before its own alarm one minute after -timeout.
ROW_LIMIT=300
MARGIN=90

IFS='
'
for row in $FILTERED; do
  [ -z "$row" ] && continue
  IFS="$OLDIFS"
  kind="$(echo "$row" | cut -d'|' -f1)"
  extreme="$(echo "$row" | cut -d'|' -f2)"
  pkg="$(echo "$row" | cut -d'|' -f3)"
  envassign="$(echo "$row" | cut -d'|' -f4)"

  echo ""
  echo "=== db-compat: $kind ($extreme) — $envassign ==="
  budget=$ROW_LIMIT
  if [ -n "${DB_COMPAT_DEADLINE:-}" ]; then
    left=$(( DB_COMPAT_DEADLINE - $(date +%s) - MARGIN ))
    [ "$left" -ge "$budget" ] || budget=$left
  fi
  if [ "$budget" -lt 30 ]; then
    echo "db-compat: no time left for $kind ($extreme) before the job deadline" >&2
    status=1
  else
    set +e
    env $envassign go test -count=1 -timeout "${budget}s" $pkg
    status=$?
    set -e
  fi

  if [ "$status" = "0" ]; then
    RESULTS="$RESULTS$kind|$extreme|$envassign|PASS
"
  else
    RESULTS="$RESULTS$kind|$extreme|$envassign|FAIL
"
    FAILED=1
  fi
done
IFS="$OLDIFS"

echo ""
echo "=== db-compat summary ==="
printf '%-14s %-6s %-70s %s\n' "KIND" "EXTREME" "IMAGE(S)" "RESULT"
printf '%s' "$RESULTS" | while IFS='|' read -r kind extreme envassign result; do
  [ -z "$kind" ] && continue
  printf '%-14s %-6s %-70s %s\n' "$kind" "$extreme" "$envassign" "$result"
done

if [ "$FAILED" = "1" ]; then
  echo "db-compat: FAILED — see above" >&2
  exit 1
fi

echo "db-compat: all pairs passed"
