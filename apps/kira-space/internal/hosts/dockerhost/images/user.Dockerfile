FROM @BASE@
USER root
# Host user: uid 1000 named kira, reused when the base already has a uid 1000 (any name).
# useradd (Debian) or adduser (busybox) makes it; /opt/kira is where the runner is copied.
RUN set -eu; \
    if ! grep -q '^[^:]*:[^:]*:1000:' /etc/passwd; then \
      if command -v useradd >/dev/null 2>&1; then useradd -m -u 1000 -s /bin/sh kira; \
      elif command -v adduser >/dev/null 2>&1; then adduser -D -u 1000 -s /bin/sh kira; \
      else echo "kira: base image has neither useradd nor adduser" >&2; exit 1; fi; \
    fi; \
    mkdir -p /opt/kira/bin /opt/kira/runner /kira/work /home/kira; \
    chown -R 1000:1000 /opt/kira /kira /home/kira
LABEL kira.host="1"
