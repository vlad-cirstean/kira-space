# Check pipeline

Each check runs once per content, as late as safe. Process rules: `docs/WORKING_AGREEMENT.md` "Checks".
Hook and stamp usage: `docs/DEV_ENVIRONMENT.md` "`lint:all`: parallel members and stamps".

## Where each check runs

A check runs where its input is final, or where a late catch costs more than the check.

| Point | Runs | Not here |
|---|---|---|
| Edit loop | `cargo.sh check -p <crate>`, touched typecheck project | clippy |
| Commit (fast gate) | rustfmt of touched crates, gofmt of staged files, `biome check --staged` | every rule check, clippy, cargo-shear, typecheck |
| Stream end, once | `cargo.sh lint` for own crates, own tests and specs, touched typecheck project, `lint:rules` when TS, Vue or CSS changed | dependents, whole workspace, `lint:all`, `rust-check` |
| Join, once per wave | `cargo.sh check --workspace --all-targets --all-features --locked`, `lint:rules`, typecheck when two streams touched TS | clippy, tests, `lint:all` |
| Wave gate, once, after the fixer | `rust-check`, `lint:all`, `lint:dup`, typecheck, Go lint and tests of changed packages, the wave's tier A specs, boot | a separate gate at join or landing |
| Phase end, once | `bun run check:phase <phase start commit>`: every `lint:rules` member, golangci-lint (root and nested modules), Go and TS dead code, import cycles, licences, `lint:dup`, Go tests of changed packages, `rust-check` of touched crates, on Linux `test:gpui:desktop` when Rust or Go changed | a second real run on the same content |
| Push (light gate) | branch-name and clean-tree guards, rustfmt, gofmt of changed files, `go build`, typecheck of changed code, `cargo check --all-targets --all-features` of touched crates and dependents; `biome check` when config changed | rule checks, duplication, crate rules, cargo-shear, clippy, tests, dead code |
| Heavy batch, phase freeze | everything, stamps ignored, plus `test:unit` and the batch table's suites | - |
| CI, when a PR exists | macOS compile, shards, container matrix, audits, the `lint:rules` members, golangci-lint (macOS and Linux, root and nested modules), dead code, cycles, licences, `lint:dup`, `rust-check` (whole workspace), UI specs on both drivers, phone app specs, the look compare's self-check, the real-window GPUI specs, macOS app bundle and clippy on macOS, packaged Linux app start | - |

- `scripts/phase-check.sh` holds no check of its own: it calls `lint-rules.ts`, `lint-all.ts`, `stamped.ts` and `rust-check.sh`.
- Its `base` argument scopes Go tests, nested lint and Rust; without it the merge base with `origin/main`.
- The spec lock's "commit harness changes alone" rule reads the staged list and every commit since the check base, so CI
  (`lint:rules`, full history) and `check:phase` hold it; no hook does.
- With no review in a wave, the wave gate follows the join and the combination check is dropped.
- Clippy uses the gate's flags (`--locked --all-targets --all-features`); other feature flags make cargo build a second variant.
- Shared target dir keeps member artefacts apart per worktree: joining in the main checkout each time avoids a full rebuild.
- One gate at a time, through `scripts/build-gate.sh batch`: two at once slow each other.
- CI's `rust` job runs `scripts/rust-check.sh` with no argument: every crate, `check:phase` only the touched ones.

## Stamps

A member with a green receipt for the same digest is skipped, wherever the receipt was written. Owner: `scripts/lintStamp.ts`
(`inputsDigest`, `isFresh`, `runSet`); `scripts/stamped.ts` wraps one scoped command, its string part of the digest.

- Store: `<git common dir>/kira-stamps/<member>/<digest>`, one receipt per digest (`KIRA_STAMP_DIR` moves it). Shared by all
  worktrees of the clone, outside every checkout, never committed. Receipts older than 14 days go.
- Digest: member command, runner scripts, working-tree and index blob id of each file the member reads, install state
  (`bun.lock`, Bun version) when `installed`, Go version when `go`, Rust toolchain when `rust`, spec lock and pending list at
  `HEAD` and base when `history`. Git-ignored inputs (`frontend/bindings`, `dist`, `dist-mobile`) are hashed by content for the
  members that read them.
- Digest per member, never one key for the whole tree: a docs or handover commit changes the tree id after nearly every gate.
- Written after green only, and only when the digest is unchanged after the run: an edit made mid-run is never vouched for.
  A red run writes `<digest>.log`, no receipt; a fixer reads the log instead of rerunning.
- Ignored with `--full`, `KIRA_LINT_FULL=1`, `CI`. No stamp from CI, `--full` or an interrupted run.
- Push needs `HEAD` as the pushed commit and a clean tree, since checks read the working tree.
- `KIRA_CHECK_BASE` is the base of the spec-lock append-only and pending-list rules. `check:phase` sets it to its `base`.
  A join exports it as the chapter tip: a replay runs no hook, so `HEAD` would be the change itself and the rule would
  pass. Without it: `HEAD`, PR merge base in CI.
- Phase freeze and heavy batches run full mode: it catches a wrong key.

Stamped: `lint:all` and `lint:rules` members; under `stamped.ts`: nested golangci, `go test` and `lint:dup` (`check:phase`), typecheck
(pre-push), `rust-check` (both). Unstamped: `go build`, gofmt.

`lint:dup`: a metric or family without entry in `scripts/dedup/baseline.json` counts as 0.

## Not done

No warm or background check on a timer, save or idle. No per-crate Rust keys, remote cache or sccache. No check dropped, no
baseline raised, no `--no-verify` as a normal path. No larger commits to save hooks: small commits are what a restart resumes from.
