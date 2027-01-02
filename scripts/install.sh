#!/bin/sh
# kira-install-contract: 2
# Self-update: the app runs this script with --wait-pid/--notify-fd, stages the new bundle, hands
# off over fd 3, then quits once it reads the hand-off. The app never overwrites its own running
# binary.
set -eu


log() {
  TS="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
  printf '%s\n' "[$TS] $1" >&2
  if [ -z "$NOTIFY_FD" ]; then
    printf '%s\n' "[$TS] $1" >>"$LOG" 2>/dev/null || true
  fi
}

die() {
  FAIL_MSG="$1"
  log "ERROR: $1"
  exit 1
}

# The index lists every eligible release, one line each:
#   v0.3.3 kira-space-macos-arm64.dmg 43912345 sha256:<64 lowercase hex>
# Order is never trusted. The awk avoids {n} intervals and gawk-isms: macOS ships BWK awk.

# index_check FILE: exit 0 only for a well-formed index (the rules of kira-release's parse_index).
index_check() {
  awk '
    BEGIN { FS = "[ ]" }
    NR == 1 { if ($0 != "# kira-release-index 1") bad = 1; next }
    {
      n++
      if (NF != 4) { bad = 1; next }
      if ($1 !~ /^v(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)$/) bad = 1
      if ($2 == "") bad = 1
      if ($3 !~ /^[1-9][0-9]*$/ || length($3) > 15) bad = 1
      if (length($4) != 71 || $4 !~ /^sha256:[0-9a-f]+$/) bad = 1
      if ($1 in seen) bad = 1
      seen[$1] = 1
    }
    END { exit ((bad || n == 0) ? 1 : 0) }
  ' "$1"
}

# index_max FILE: the highest tag with a $ASSET line.
index_max() {
  awk -v a="$ASSET" '
    NR > 1 && $2 == a {
      split(substr($1, 2), p, ".")
      x = p[1] + 0; y = p[2] + 0; z = p[3] + 0
      if (!have || x > ma || (x == ma && (y > mb || (y == mb && z > mc)))) {
        have = 1; ma = x; mb = y; mc = z; tag = $1
      }
    }
    END { if (have) print tag }
  ' "$1"
}

# index_entry FILE TAG: "<size> <digest>" of the release's $ASSET, or nothing.
index_entry() {
  awk -v t="$2" -v a="$ASSET" 'NR > 1 && $1 == t && $2 == a { print $3, $4; exit }' "$1"
}

# fetch_index: $WORK/index.txt from the latest release (no API rate limit).
fetch_index() {
  INDEX_FILE="$WORK/index.txt"
  set +e
  HTTP_STATUS="$(curl --proto "$CURL_PROTO" --proto-redir "$CURL_PROTO" --tlsv1.2 -fsSL \
    --connect-timeout 20 --retry 3 --retry-delay 2 --max-filesize 1048576 \
    -o "$INDEX_FILE" -w '%{http_code}' \
    "$GH_WEB/releases/latest/download/$INDEX_ASSET" </dev/null)"
  CURL_STATUS=$?
  set -e
  if [ "$CURL_STATUS" = "0" ]; then
    index_check "$INDEX_FILE" || die "release index is malformed"
  else
    die "couldn't reach GitHub to read the release index (curl exit $CURL_STATUS, HTTP $HTTP_STATUS)"
  fi
}

# resolve_release REQ_TAG: sets TAG (REQ_TAG, else the newest release), ASSET_SIZE, ASSET_DIGEST.
resolve_release() {
  fetch_index
  TAG="$1"
  if [ -z "$TAG" ]; then
    TAG="$(index_max "$INDEX_FILE")"
    [ -n "$TAG" ] || die "no published release yet"
  fi
  ENTRY="$(index_entry "$INDEX_FILE" "$TAG")"
  [ -n "$ENTRY" ] || die "release $TAG is not a published release (not in the release index)"
  ASSET_SIZE="${ENTRY% *}"
  ASSET_DIGEST="${ENTRY#* }"
}

# download_release: $WORK/app.dmg for $TAG, checked against the index's size and sha256.
download_release() {
  # --speed-limit/--speed-time: abort a stalled transfer instead of hanging forever.
  set +e
  HTTP_STATUS="$(curl --proto "$CURL_PROTO" --proto-redir "$CURL_PROTO" --tlsv1.2 -fsSL \
    --connect-timeout 20 --retry 3 --retry-delay 2 --speed-limit 1024 --speed-time 60 \
    -o "$WORK/app.dmg" -w '%{http_code}' \
    "$GH_WEB/releases/download/$TAG/$ASSET" </dev/null)"
  CURL_STATUS=$?
  set -e
  if [ "$CURL_STATUS" != "0" ]; then
    if [ "$HTTP_STATUS" = "404" ]; then
      die "release $TAG is not a published release (its disk image is gone, HTTP 404)"
    fi
    die "couldn't download $APP_NAME (curl exit $CURL_STATUS, HTTP $HTTP_STATUS)"
  fi

  GOT_SIZE="$(wc -c <"$WORK/app.dmg" | tr -d ' ')"
  if [ "$GOT_SIZE" != "$ASSET_SIZE" ]; then
    die "downloaded file size ($GOT_SIZE bytes) does not match the release's reported size ($ASSET_SIZE bytes)"
  fi

  WANT_HASH="${ASSET_DIGEST#sha256:}"
  GOT_HASH="$(shasum -a 256 "$WORK/app.dmg" </dev/null | awk '{print $1}')"
  if [ "$GOT_HASH" != "$WANT_HASH" ]; then
    die "downloaded file's sha256 does not match the release's reported digest"
  fi
}

main() {
  PATH=/usr/bin:/bin:/usr/sbin:/sbin
  export PATH
  umask 022

  RAW_BASE="https://raw.githubusercontent.com/vlad-cirstean/kira-space/main/scripts/install.sh"

  WAIT_PID="" NOTIFY_FD="" LOG="" REQ_TAG="" TAG="" ASSET_SIZE="" ASSET_DIGEST=""
  # Kira Space is the only app.
  APP_NAME="Kira Space"
  BUNDLE_ID="com.kirathecat.kira-space"
  ASSET="kira-space-macos-arm64.dmg"
  INDEX_ASSET="kira-space-releases.txt"
  GH_WEB="https://github.com/vlad-cirstean/kira-space"
  CURL_PROTO="=https"
  SLUG="space"
  LOG_NAME="Kira Space"
  WORK="" STAGE="" MNT=""
  MOUNTED=0
  HANDED_OFF=0
  FAIL_MSG=""

  # cleanup is the only exit path (trap EXIT); shellcheck's flow skips trap-registered functions and
  # misreads it as dead.
  # shellcheck disable=SC2317,SC2329
  cleanup() {
    STATUS=$?

    if [ "$MOUNTED" = "1" ]; then
      hdiutil detach "$MNT" >/dev/null 2>&1 </dev/null \
        || hdiutil detach "$MNT" -force >/dev/null 2>&1 </dev/null || true
    fi
    [ -n "$WORK" ] && rm -rf "$WORK"
    # Only the exact mktemp path this run made, never a glob.
    [ -n "$STAGE" ] && rm -rf "$STAGE"

    # Non-zero after HANDED_OFF=1 (the app quit on our word): nothing is open, so this alone reopens
    # the app and alerts.
    if [ "$STATUS" != "0" ] && [ "$HANDED_OFF" = "1" ]; then
      if [ -d "/Applications/$APP_NAME.app" ]; then
        open "/Applications/$APP_NAME.app" >/dev/null 2>&1 </dev/null || true
        ALERT_MSG="$FAIL_MSG Details: ~/Library/Logs/$LOG_NAME/install.log"
      else
        ALERT_MSG="$FAIL_MSG Details: ~/Library/Logs/$LOG_NAME/install.log. To reinstall: curl -fsSL $RAW_BASE | sh"
      fi
      # argv-passed strings, never interpolated into the AppleScript source itself.
      osascript - "$APP_NAME couldn't update" "$ALERT_MSG" >/dev/null 2>&1 <<'APPLESCRIPT_EOF' || true
on run argv
  display alert (item 1 of argv) message (item 2 of argv)
end run
APPLESCRIPT_EOF
    fi

    exit "$STATUS"
  }

  trap 'exit 130' INT TERM HUP

  for ARG in "$@"; do
    case "$ARG" in
      --wait-pid=*) WAIT_PID="${ARG#--wait-pid=}" ;;
      --notify-fd=*) NOTIFY_FD="${ARG#--notify-fd=}" ;;
      --tag=*) REQ_TAG="${ARG#--tag=}" ;;
      *)
        echo "usage: install.sh [--tag=vX.Y.Z] [--wait-pid=<pid> --notify-fd=<3-9>]" >&2
        exit 2
        ;;
    esac
  done

  if [ -n "$WAIT_PID" ] || [ -n "$NOTIFY_FD" ]; then
    if [ -z "$WAIT_PID" ] || [ -z "$NOTIFY_FD" ]; then
      echo "usage: --wait-pid and --notify-fd must both be given, or neither" >&2
      exit 2
    fi
    case "$WAIT_PID" in
      '' | *[!0-9]*)
        echo "usage: --wait-pid must match ^[0-9]+\$" >&2
        exit 2
        ;;
    esac
    case "$NOTIFY_FD" in
      3 | 4 | 5 | 6 | 7 | 8 | 9) ;;
      *)
        echo "usage: --notify-fd must match ^[3-9]\$" >&2
        exit 2
        ;;
    esac
  fi

  # --tag is interpolated into the release URL below, so only this shape passes.
  if [ -n "$REQ_TAG" ] && ! expr "$REQ_TAG" : 'v[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*$' >/dev/null; then
    echo "usage: --tag must match ^v[0-9]+\.[0-9]+\.[0-9]+\$" >&2
    exit 2
  fi
  LOG="$HOME/Library/Logs/$LOG_NAME/install.log"
  mkdir -p "$(dirname "$LOG")"
  chmod 700 "$(dirname "$LOG")" 2>/dev/null || true
  if [ -z "$NOTIFY_FD" ] && [ -f "$LOG" ]; then
    LOG_SIZE="$(wc -c <"$LOG" | tr -d ' ')"
    if [ "$LOG_SIZE" -gt 1048576 ]; then
      : >"$LOG"
    fi
  fi
  if [ -n "$NOTIFY_FD" ]; then
    MODE_LABEL="self-update"
  else
    MODE_LABEL="interactive"
  fi
  log "kira-install starting: mode=$MODE_LABEL pid=$$"

  if [ "$(sysctl -n hw.optional.arm64 2>/dev/null || echo 0)" != "1" ]; then
    die "this Mac is not Apple Silicon (arm64) — $APP_NAME requires macOS 26+ on Apple Silicon"
  fi
  OS_MAJOR="$(sw_vers -productVersion | cut -d. -f1)"
  case "$OS_MAJOR" in
    '' | *[!0-9]*) die "couldn't read this Mac's macOS version" ;;
  esac
  if [ "$OS_MAJOR" -lt 26 ]; then
    die "macOS $OS_MAJOR is too old — $APP_NAME requires macOS 26 or later"
  fi
  if [ ! -d /Applications ] || [ ! -w /Applications ]; then
    die "/Applications isn't writable by this user — run as an admin user."
  fi

  WORK="$(mktemp -d "${TMPDIR:-/tmp}/kira-install.XXXXXX")"
  STAGE="$(mktemp -d "/Applications/.$SLUG-install.XXXXXX")"
  MNT="$WORK/mnt"
  mkdir -p "$MNT"

  trap cleanup EXIT
  trap 'exit 130' INT TERM HUP

  # The app always passes --tag; interactive mode is a clean install or reinstall and takes the
  # newest.
  resolve_release "$REQ_TAG"

  download_release

  hdiutil attach -nobrowse -readonly -noautoopen -mountpoint "$MNT" "$WORK/app.dmg" \
    >/dev/null </dev/null \
    || die "couldn't mount the downloaded disk image"
  MOUNTED=1
  [ -d "$MNT/$APP_NAME.app" ] || die "$APP_NAME.app was not found on the downloaded disk image"
  # ditto, not cp -R: keeps symlinks, xattrs and the code signature.
  ditto "$MNT/$APP_NAME.app" "$STAGE/$APP_NAME.app" </dev/null \
    || die "couldn't copy $APP_NAME.app from the disk image"
  hdiutil detach "$MNT" >/dev/null </dev/null || die "couldn't unmount the downloaded disk image"
  MOUNTED=0

  if ! codesign --verify --deep --strict "$STAGE/$APP_NAME.app" >/dev/null 2>&1 </dev/null; then
    die "codesign verification failed for the downloaded $APP_NAME.app"
  fi
  GOT_ID="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' \
    "$STAGE/$APP_NAME.app/Contents/Info.plist" 2>/dev/null || echo '')"
  if [ "$GOT_ID" != "$BUNDLE_ID" ]; then
    die "downloaded app's bundle id ('$GOT_ID') does not match the expected '$BUNDLE_ID'"
  fi
  WANT_VERSION="${TAG#v}"
  GOT_VERSION="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' \
    "$STAGE/$APP_NAME.app/Contents/Info.plist" 2>/dev/null || echo '')"
  if [ "$GOT_VERSION" != "$WANT_VERSION" ]; then
    die "downloaded app's version ('$GOT_VERSION') does not match the release tag ('$WANT_VERSION')"
  fi

  if [ -n "$NOTIFY_FD" ]; then
    eval "printf 'staged %s\\n' \"\$TAG\" >&$NOTIFY_FD"
    eval "exec $NOTIFY_FD>&-"
    HANDED_OFF=1

    WAITED=0
    while kill -0 "$WAIT_PID" 2>/dev/null; do
      if [ "$WAITED" -ge 60 ]; then
        die "$APP_NAME didn't quit"
      fi
      sleep 1
      WAITED=$((WAITED + 1))
    done
  fi

  # Process name is the bundle executable.
  if pgrep -xq "$APP_NAME" </dev/null; then
    if [ -n "$NOTIFY_FD" ]; then
      die "$APP_NAME was reopened before the update finished"
    fi
    die "Quit $APP_NAME first, then rerun."
  fi

  trap '' INT TERM HUP
  if [ -d "/Applications/$APP_NAME.app" ]; then
    mv "/Applications/$APP_NAME.app" "$STAGE/previous.app" \
      || die "couldn't move the installed $APP_NAME.app aside"
  fi

  set +e
  MV_ERR="$(mv "$STAGE/$APP_NAME.app" "/Applications/$APP_NAME.app" 2>&1 >/dev/null)"
  MV_STATUS=$?
  set -e
  if [ "$MV_STATUS" != "0" ]; then
    if [ -d "$STAGE/previous.app" ]; then
      mv "$STAGE/previous.app" "/Applications/$APP_NAME.app" 2>/dev/null || true
    fi
    trap 'exit 130' INT TERM HUP
    case "$MV_ERR" in
      *"Operation not permitted"*)
        die "couldn't install $APP_NAME.app into /Applications: Operation not permitted. On macOS 13+, allow this under System Settings > Privacy & Security > App Management, then try again."
        ;;
      *)
        die "couldn't install $APP_NAME.app into /Applications: $MV_ERR"
        ;;
    esac
  fi
  trap 'exit 130' INT TERM HUP

  open "/Applications/$APP_NAME.app" </dev/null >/dev/null 2>&1 \
    || die "$APP_NAME installed but couldn't be opened automatically — open it from /Applications"
  log "installed $TAG"
  exit 0
}

[ "${KIRA_INSTALL_SOURCE_ONLY:-}" = 1 ] || main "$@"
