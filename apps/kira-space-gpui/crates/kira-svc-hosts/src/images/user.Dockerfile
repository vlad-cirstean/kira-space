FROM @BASE@
USER root
# Host user: uid 1000 named kira, reused when the base already has a uid 1000 (any name).
# useradd (Debian) or adduser (busybox) makes it; /opt/kira is where the runner is copied.
# /etc/profile.d/kira.sh restores the image PATH that Debian and Alpine /etc/profile reset for a
# login shell, so kira-git and the base image tools stay reachable.
RUN set -eu; \
    if ! grep -q '^[^:]*:[^:]*:1000:' /etc/passwd; then \
      if command -v useradd >/dev/null 2>&1; then useradd -m -u 1000 -s /bin/sh kira; \
      elif command -v adduser >/dev/null 2>&1; then adduser -D -u 1000 -s /bin/sh kira; \
      else echo "kira: base image has neither useradd nor adduser" >&2; exit 1; fi; \
    fi; \
    mkdir -p /opt/kira/bin /opt/kira/runner /kira/work /home/kira; \
    chown -R 1000:1000 /opt/kira /kira /home/kira; \
    mkdir -p /etc/profile.d; \
    printf '%s\n' \
      'case ":$PATH:" in *:/opt/kira/bin:*) ;; *) PATH="/opt/kira/bin:'"$PATH"':$PATH" ;; esac' \
      'for d in "$HOME/.local/bin" "${GOPATH:-$HOME/go}/bin" "${BUN_INSTALL:-$HOME/.bun}/bin"; do' \
      '  [ -d "$d" ] || continue' \
      '  case ":$PATH:" in *":$d:"*) ;; *) PATH="$PATH:$d" ;; esac' \
      'done' \
      'export PATH' > /etc/profile.d/kira.sh; \
    chmod 0644 /etc/profile.d/kira.sh
LABEL kira.host="1"
