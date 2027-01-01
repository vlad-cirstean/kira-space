# Early review, stream 2: what stays open

Of the findings on sandbox, agent hooks, host shipping, row move and runner redaction (base `5442f94dc1`, tip
`0ac610cdea`), one is open. It goes with the removal of the Go tree. Crates are in `apps/kira-space-gpui/crates/`.

## Minor

10. `kira-svc-agents/src/opencode/hooks.rs:16`. `PLUGIN` is read from `internal/harness/opencode/hooks/plugin.js`, a file
    of the Go tree, while the Claude shim beside it is its own copy. Failure: removing the Go package breaks the Rust
    build, and N34 never scans the text that ships. Direction: keep the file in the crate, and a parity test until the Go
    package goes.
