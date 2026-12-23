# Check pipeline

Each check runs once per content, as late as safe. Process rules: `docs/WORKING_AGREEMENT.md` "Checks".
Hook and stamp usage: `docs/DEV_ENVIRONMENT.md` "`lint:all`: parallel members and stamps".

## Where each check runs

A check runs where its input is final, or where a late catch costs more than the check.

| Point | Runs | Not here |
|---|---|---|
| Edit loop | `cargo.sh check -p <crate>`, touched typecheck project | clippy |
| Commit (fast gate) | rustfmt of touched crates, `biome check --staged`, `conventions`, `docs` | clippy, cargo-shear, other rules, typecheck |
| Stream end, once | `cargo.sh lint` for own crates, own tests and specs, touched typecheck project, `lint:rules` when TS, Vue or CSS changed | dependents, whole workspace, `lint:all`, `rust-check` |
| Join, once per wave | `cargo.sh check --workspace --all-targets --all-features --locked`, `lint:rules`, typecheck when two streams touched TS | clippy, tests, `lint:all` |
| Wave gate, once, after the fixer | `rust-check`, `lint:all`, `lint:dup`, typecheck, Go lint and tests of changed packages, the wave's tier A specs, boot | a separate gate at join or landing |
| Push (heavy gate) | branch-name check, then the same members over the pushed range, from stamps | a second real run on the same content |
| Heavy batch, phase freeze | everything, stamps ignored, plus `test:unit` and the batch table's suites | - |
| CI, when a PR exists | macOS compile, shards, container matrix, audits | - |

- `conventions` stays at commit: the spec lock's "commit harness changes alone" rule reads the staged list, so only a commit
  sees it. A commit made with `--no-verify` meets every other check at push.
- With no review in a wave, the wave gate follows the join and the combination check is dropped.
- Clippy uses the gate's flags (`--locked --all-targets --all-features`); other feature flags make cargo build a second variant.
- Shared target dir keeps member artefacts apart per worktree: joining in the main checkout each time avoids a full rebuild.
- One gate at a time, through `scripts/build-gate.sh batch`: two at once slow each other.
- CI runs no Rust check; local gates are the only net for Rust until a PR exists.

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
- `KIRA_CHECK_BASE` is the base of the spec-lock append-only and pending-list rules. Push sets it to the remote tip (merge base
  with `origin/main` for a new branch). A join exports it as the chapter tip: a replay runs no hook, so `HEAD` would be the
  change itself and the rule would pass. Without it: `HEAD` at commit, PR merge base in CI.
- Phase freeze and heavy batches run full mode: it catches a wrong key.

Stamped: `lint:all` and `lint:rules` members; under `stamped.ts` in pre-push: golangci, `go test`, typecheck, `lint:dup`,
`rust-check`. Unstamped: `go build`.

## Not done

No warm or background check on a timer, save or idle. No per-crate Rust keys, remote cache or sccache. No check dropped, no
baseline raised, no `--no-verify` as a normal path. No larger commits to save hooks: small commits are what a restart resumes from.
