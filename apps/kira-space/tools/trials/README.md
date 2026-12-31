# Trials

Throwaway code that decides library questions. Own cargo workspace, not part of the app.

Run from the repository root (`scripts/cargo.sh` changes into `apps/kira-space-gpui`, hence the path):

    scripts/cargo.sh test --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mux
    scripts/cargo.sh lint --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mux
    scripts/cargo.sh test --release --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mux --test bench -- --ignored --nocapture

`trial-shell check` runs every process rule; `trial-shell` alone asks your login shell for its
environment and prints variable names and the time, never values:

    scripts/cargo.sh run --release --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-proc -- check

Static runner probe. musl's allocator is too slow, so it takes mimalloc, which is C code and needs
`cargo-zigbuild` (0.25.1) with `ziglang` on `PATH`, and the musl target of each architecture:

    scripts/cargo.sh zigbuild --release --target x86_64-unknown-linux-musl --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-static --features mimalloc

The binary runs every check without arguments; `alloc` prints the seconds of the allocation loop.

SQLite (needs `go`), and the Docker client (a running local engine, `openssl`, the `docker` CLI and
the image `mirror.gcr.io/library/alpine:3.20`):

    scripts/cargo.sh test --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-sqlite -- --nocapture
    scripts/cargo.sh test --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-docker -- --nocapture

Keychain and Touch ID. Off macOS only the decryption and the safety checks run, and the macOS code
type checks without SQLite:

    scripts/cargo.sh test --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mac
    scripts/cargo.sh check --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mac --target aarch64-apple-darwin --no-default-features --all-targets

`Kira Trial.app`, on a Mac: `apps/kira-space/tools/trials/mac/package.sh <output directory>`.
