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
