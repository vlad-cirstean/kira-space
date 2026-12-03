#!/bin/sh
# ci-apt-install.sh <package>...: bounded, retried apt install for Linux CI, as a slow mirror
# trickles data and no apt timeout fires (libwebkitgtk hung 865 s).
set -eu
SCRIPT_DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
# shellcheck source=./lib.sh
. "$SCRIPT_DIR/lib.sh"
[ $# -ge 1 ] || { echo "usage: $0 <package>..." >&2; exit 2; }

# A conf file, not -o flags: Playwright's own apt-get calls read it too.
printf '%s\n' 'Acquire::Retries "3";' 'Acquire::http::Timeout "30";' 'Acquire::https::Timeout "30";' |
  sudo tee /etc/apt/apt.conf.d/80-ci-retries >/dev/null

MIRRORS=/etc/apt/apt-mirrors.txt
round=1
while :; do
  # Only the download is bounded: killing dpkg mid-unpack makes every retry fail; the step's
  # timeout-minutes covers unpack and configure.
  if sudo dpkg --configure -a &&
    retry 3 45 sudo apt-get update &&
    retry 1 150 sudo apt-get install --download-only -y "$@" &&
    sudo apt-get install -y "$@"; then
    exit 0
  fi
  [ "$round" -lt 2 ] || { echo "ci-apt-install: failed after $round rounds" >&2; exit 1; }
  # Mirrors are tried in order (Azure first), so a retry stays slow; the edit persists for later apt
  # steps.
  if [ -f "$MIRRORS" ] && [ "$(grep -c . "$MIRRORS")" -gt 1 ]; then
    echo "ci-apt-install: dropping mirror: $(head -n 1 "$MIRRORS")" >&2
    sudo sed -i 1d "$MIRRORS"
  fi
  sleep 10
  round=$((round + 1))
done
