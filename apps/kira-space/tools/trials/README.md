# Trials

Throwaway code that decides library questions. Own cargo workspace, not part of the app.

Run from the repository root (`scripts/cargo.sh` changes into `apps/kira-space-gpui`, hence the path):

    scripts/cargo.sh test --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mux
    scripts/cargo.sh lint --manifest-path ../kira-space/tools/trials/Cargo.toml -p trial-mux
