# Trials

Throwaway code for the owner's Mac check of keychain, Touch ID and login shell. Own cargo workspace,
not part of the app. The other trials and their results: `docs/v0.4.10/plans/P1006.md`.

Run from the repository root (`scripts/cargo.sh` changes into `apps/kira-space-gpui`, hence the path).

`Kira Trial.app`, on a Mac: `apps/kira-space/tools/trials/mac/package.sh <output directory>`.

Off macOS only the decryption and the safety checks run, and the macOS code type checks without
SQLite:

    scripts/cargo.sh test --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mac
    scripts/cargo.sh check --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mac --target aarch64-apple-darwin --no-default-features --all-targets

`trial-shell`, the app's button "Shell", runs the app's own login shell probe (`kira-process`: a new
session, no controlling terminal) and prints variable names and the time, never values:

    scripts/cargo.sh run --release --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-proc
