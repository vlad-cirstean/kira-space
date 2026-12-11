# kira-dev: the default Docker host image. Kira ships this text only; your Docker builds it.
# No credentials go in: Kira passes no build args, and the agent signs in by hand inside the host.
#
# Pins (bump together, then update each checksum below):
#   Debian trixie-slim, index digest below; apt from snapshot.debian.org 20261123T000000Z
#   Node 26.14.0 (Active LTS), Go 1.27.5, bun 1.4.4, uv 0.13.13, Claude Code 2.1.337
#
# Licences of what lands in the image (none is linked into or shipped by Kira): Debian packages
# under their own licences (git GPL-2.0, bash GPL-3.0, curl curl, jq MIT, ripgrep MIT or Unlicense,
# make GPL-3.0, gcc and binutils GPL-3.0 with runtime exception, python3 PSF-2.0, procps GPL-2.0+,
# openssh-client BSD); Node MIT, Go BSD-3, bun MIT, uv MIT or Apache-2.0; Claude Code is Anthropic's
# proprietary agent CLI, installed from npm by your build, not redistributed.
FROM mirror.gcr.io/library/debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0

ARG TARGETARCH
ENV DEBIAN_FRONTEND=noninteractive

# xz-utils and unzip only unpack the toolchain archives below.
RUN set -eu; \
    printf '%s\n' \
      'Types: deb' \
      'URIs: http://snapshot.debian.org/archive/debian/20261123T000000Z' \
      'Suites: trixie trixie-updates' \
      'Components: main' \
      'Signed-By: /usr/share/keyrings/debian-archive-keyring.pgp' \
      '' \
      'Types: deb' \
      'URIs: http://snapshot.debian.org/archive/debian-security/20261123T000000Z' \
      'Suites: trixie-security' \
      'Components: main' \
      'Signed-By: /usr/share/keyrings/debian-archive-keyring.pgp' \
      > /etc/apt/sources.list.d/debian.sources; \
    apt-get -o Acquire::Check-Valid-Until=false update; \
    apt-get install -y --no-install-recommends \
      git bash ca-certificates curl jq ripgrep make build-essential \
      python3 python3-pip python3-venv procps less openssh-client xz-utils unzip; \
    rm -rf /var/lib/apt/lists/*

RUN set -eu; \
    case "$TARGETARCH" in \
      amd64) NODE_ARCH=x64;   NODE_SHA=9d71dc178e15eb59247e7acfc863b1ad501d0c8feffbec81ff775d43cfb0e8f1; \
             GO_SHA=174b28eaedab04ef98bf14ee72d24122d14f66fcde618c76028b61d9f88fff91; \
             BUN_ARCH=x64;     BUN_SHA=bf8ccbfb2b0b80159e0f9a6d15c55317add8077534dbc6130a3edb52fccb395c; \
             UV_ARCH=x86_64;   UV_SHA=f5721ccf97321af0b405ca7d615a830a332848e3dfb293bcd93e95c829ab37a9 ;; \
      arm64) NODE_ARCH=arm64; NODE_SHA=99064162db575e6a4cf77a6c34ea278b41d535808078766ec6ebd833915e872b; \
             GO_SHA=6646f0fca41f88090aef3ebbfc2b93a80b33c329f16f8a140302809eea0ebbdb; \
             BUN_ARCH=aarch64; BUN_SHA=baa6bb36f51d6e58561e02bbea825038a9df454f673d6d776e8bbf86f8c7850e; \
             UV_ARCH=aarch64;  UV_SHA=0fde2c32458c8679c6abfd391a99a3c313527d777859ac2331aa9882bff0aa9e ;; \
      *) echo "kira-dev: unsupported architecture $TARGETARCH" >&2; exit 1 ;; \
    esac; \
    fetch() { curl -fsSL --retry 3 -o "$2" "$1"; echo "$3  $2" | sha256sum -c -; }; \
    cd /tmp; \
    fetch "https://nodejs.org/dist/v26.14.0/node-v26.14.0-linux-$NODE_ARCH.tar.xz" node.tar.xz "$NODE_SHA"; \
    tar -xJf node.tar.xz -C /usr/local --strip-components=1 --no-same-owner; \
    fetch "https://go.dev/dl/go1.27.5.linux-$TARGETARCH.tar.gz" go.tar.gz "$GO_SHA"; \
    tar -xzf go.tar.gz -C /usr/local --no-same-owner; \
    fetch "https://github.com/oven-sh/bun/releases/download/bun-v1.4.4/bun-linux-$BUN_ARCH.zip" bun.zip "$BUN_SHA"; \
    unzip -q bun.zip; install -m 0755 "bun-linux-$BUN_ARCH/bun" /usr/local/bin/bun; \
    fetch "https://github.com/astral-sh/uv/releases/download/0.13.13/uv-$UV_ARCH-unknown-linux-gnu.tar.gz" uv.tar.gz "$UV_SHA"; \
    tar -xzf uv.tar.gz --strip-components=1 -C /usr/local/bin --no-same-owner; \
    rm -rf /tmp/*

ENV PATH=/opt/kira/bin:/usr/local/go/bin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin \
    GOPATH=/home/kira/go

RUN npm install -g @anthropic-ai/claude-code@2.1.337 && npm cache clean --force

LABEL kira.image="kira-dev"
