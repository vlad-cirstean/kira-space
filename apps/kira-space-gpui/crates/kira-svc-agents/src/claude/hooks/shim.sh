#!/bin/sh
# Kira agent hook. Always exits 0: a non-zero exit from a PreToolUse hook blocks the agent's own
# tool call. It prints only the reply body, empty except for an answer (Stop, and a new,
# cleared or compacted SessionStart): stderr is discarded for the same reason, so a stale socket
# must not print into the agent's transcript on every tool call. An answer waits at most 3 s, then
# the agent proceeds.
exec 2>/dev/null
curl="${KIRA_AGENT_CURL:-$(command -v curl)}"
if [ "$1" = statusline ]; then
  # Statusline mode: forward rate_limits (throttled), then run the user's own statusline command so
  # its output still renders. Exits with that command's status.
  payload=$(cat)
  if [ -n "$curl" ] && [ -n "$KIRA_AGENT_HOOK_SOCKET" ] && [ -n "$KIRA_AGENT_HOOK_TOKEN" ] && [ -n "$KIRA_TERMINAL_ID" ]; then
    case "$payload" in *'"rate_limits"'*)
      case "$KIRA_TERMINAL_ID" in */*) ;; *)
        # The stamp dir is per user, private and writable in the agent sandbox; it outlives a
        # desktop restart, unlike the hook socket's dir.
        d="${TMPDIR:-/tmp}/kira-usage-$(id -u)"
        mkdir -m 700 "$d" 2>/dev/null
        if [ -d "$d" ] && [ ! -L "$d" ] && [ -O "$d" ]; then
          stamp="$d/$KIRA_TERMINAL_ID"
          now=$(date +%s)
          last=$(cat "$stamp" 2>/dev/null)
          case "$last" in ''|*[!0-9]*) last=0 ;; esac
          if [ $((now - last)) -ge 30 ]; then
            printf '%s' "$now" > "$stamp"
            find "$d" -type f -mtime +1 -exec rm -f {} + 2>/dev/null
            (printf '{"hook_event_name":"KiraUsage","statusline":%s}' "$payload" | "$curl" --silent --max-time 1 --output /dev/null \
              --unix-socket "$KIRA_AGENT_HOOK_SOCKET" \
              --header "Authorization: Bearer $KIRA_AGENT_HOOK_TOKEN" \
              --header "X-Kira-Hook-Timeout: 1" \
              --header "X-Kira-Terminal: $KIRA_TERMINAL_ID" \
              --header "Content-Type: application/json" \
              --data-binary @- \
              http://localhost/hook) >/dev/null 2>&1 &
          fi
        fi ;;
      esac ;;
    esac
  fi
  if [ -n "$KIRA_USER_STATUSLINE" ]; then
    printf '%s' "$payload" | sh -c "$KIRA_USER_STATUSLINE"
    exit $?
  fi
  exit 0
fi
[ -n "$curl" ] && [ -n "$KIRA_AGENT_HOOK_SOCKET" ] && [ -n "$KIRA_AGENT_HOOK_TOKEN" ] && [ -n "$KIRA_TERMINAL_ID" ] || exit 0
"$curl" --silent --max-time 3 \
  --unix-socket "$KIRA_AGENT_HOOK_SOCKET" \
  --header "Authorization: Bearer $KIRA_AGENT_HOOK_TOKEN" \
  --header "X-Kira-Hook-Timeout: 2" \
  --header "X-Kira-Terminal: $KIRA_TERMINAL_ID" \
  --header "Content-Type: application/json" \
  --data-binary @- \
  http://localhost/hook
exit 0
