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
- Shared target dir keeps member artefacts apart per worktree: one lasting join worktree per chapter avoids a full rebuild.
- One gate at a time, through `scripts/build-gate.sh batch`: two at once slow each other.
- CI runs no Rust check; local gates are the only net for Rust until a PR exists.

## Stamps

A member with a green stamp for the same digest is skipped, wherever the stamp was written. Owner: `scripts/lintStamp.ts`
(`inputsDigest`, `isFresh`, `writeStamp`, `runSet`), used by `scripts/lint-all.ts` and `scripts/lint-rules.ts`.

- Store: `<git common dir>/kira-lint-stamps/<set>/<member>`. Shared by all worktrees of the clone, outside every checkout, never
  committed.
- Digest: member command, runner scripts, working-tree and index blob id of each file the member reads, install state (`bun.lock`,
  Bun version) when `installed`, Go version when `go`, spec lock and pending list at `HEAD` and base when `history`.
- Digest per member, never one key for the whole tree: a docs or handover commit changes the tree id after nearly every gate.
- Written after green only, and only when the digest is unchanged after the run: an edit made mid-run is never vouched for.
  A red member writes no stamp.
- Ignored with `--full`, `KIRA_LINT_FULL=1`, `CI`. No stamp from CI, `--full` or an interrupted run.
- Push needs `HEAD` as the pushed commit and a clean tree, since checks read the working tree.
- Phase freeze and heavy batches run full mode: it catches a wrong key.

Stamped today: `lint:all` and `lint:rules` members. Clippy, cargo-shear, Rust tests, typecheck, Go build and tests, `lint:dup`
rerun at push without a stamp.

## Not done

No warm or background check on a timer, save or idle. No per-crate Rust keys, remote cache or sccache. No check dropped, no
baseline raised, no `--no-verify` as a normal path. No larger commits to save hooks: small commits are what a restart resumes from.
