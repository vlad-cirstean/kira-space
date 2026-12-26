# P969: CI plan

SPEC row: CI for the new UI (Rust checks, GPUI UI specs, macOS app build), `pr.yml` after the old UI is gone, and every
check that left the git hooks ends up in CI. Read against `9da9788c69`, 2026-12-25. `P969-ci-checks.md` is the older
coverage list; section 1 corrects it.

Two parts, same number, as split phases do (`P969 Part 1`, `P969 Part 2`):

- Part 1 lands now, old Vue UI still in the tree.
- Part 2 starts after P968 packet D and may run beside packet E. Refreshed against `1448cc3f0b`, 2026-12-26.

Method: workflow files, called scripts and `go list` read; two source-only checks run (`check-conventions` with the PR's
base, `lint:gpui-style`). Nothing built. No GPUI job has ever run in CI. Items marked "first run" are proven only there.

## 1. Coverage, checked against the workflows

### 1.1 Would fail on the first PR run

| Id | Fact | Evidence |
|---|---|---|
| F1 | `checks (Linux)` is red: `conventions` gives 14 N28 hits | `KIRA_CHECK_BASE=$(git merge-base origin/main HEAD) bun scripts/check-conventions.ts`. Commit `21ec0ca9c` holds a lock row beside 13 other files, `3af7cf879` beside `scripts/dedup/baseline.json`. No later commit clears them. Local runs miss it when their base is newer |
| F2 | `gpui-window (Linux)` stops at `go build -tags server ./apps/kira-space/cmd/kira-backend` | Job sets `bindings: "false"` and leaves `gtk` unset, so the setup action installs no GTK headers. `go list -deps -tags server` still lists Wails `internal/operatingsystem` and `internal/assetserver/webview` with `pkg-config: gtk4 webkitgtk-6.0`. This box has the headers, so it never shows here. `rust (Linux)` sets `gtk: "true"`; `ui-gpui-shard` gets them through bindings |

### 1.2 Claims confirmed

| Check | Where |
|---|---|
| `lint:rules` members, `gpui-style` included | `checks (Linux)`: `bun run lint` calls `scripts/lint-rules.ts`; `CI` turns stamps off |
| Duplication, golangci-lint (root on both systems, nested on Linux), dead code (Go, TS), cycles, licences | `checks (Linux)`, one step each |
| Go tests | go shards, `go-containers`, darwin packages in `checks (macOS)` |
| rustfmt, crate rules, cargo-shear, clippy, tests, flatc and `genwire -check` | `rust (Linux)`: `scripts/rust-check.sh`, mode `all`, whole workspace |
| Guard unit tests (`gpuiStyle`, `specLock`, `hooks`, `crates` specs) | `checks (Linux)`: `test:unit` covers `scripts/checks` |
| Types of the GPUI specs | `checks (Linux)`: `typecheck:gpui` |
| Look compare self-check, phone specs | `ui-extra (Linux)` |
| UI specs on the GPUI test host | `ui-gpui-shard`, 4 shards; pending list and `@web` left out by the config |
| Five window specs | `gpui-window (Linux)`, after F2 |
| macOS bundle and image | `app (macOS)` |

### 1.3 New checks of this chapter

| Check | In CI | Limit of that coverage |
|---|---|---|
| `lint:gpui-style` | yes, `bun run lint`. 3 s; needs `cargo metadata --no-deps` only, no registry | Green today |
| GPUI share floor | yes, inside `lint:gpui-style` as `floor/<crate>` and `look/<crate>` | A screen without an entry is held to 90 %. Four crates still have an entry (`kira-ade`, `kira-api`, `kira-core`, `kira-review`), so CI holds those four at today's value, not at 90 %. P965 removes the entries, not P969 |
| Spec lock, chain of ids | yes, `conventions` | full |
| Spec lock, harness commit alone | yes, per commit since the merge base | full |
| Spec lock append-only, pending list may only shrink | runs, proves nothing on this chapter's PR | Both compare with the merge base, and `main` holds neither file. Local `check:phase` with a phase base is the only guard now. From the next chapter on, CI compares for real |

No per-commit append-only rule: at least four landed commits (`c33c21f16e`, `1a2abfce56`, `58c26b8769`, `a30e67f1cb`) re-chain
a stream's own rows after a rebase, which is the documented way out of a fork. The chain check still catches a lost row.

### 1.4 Gaps

| Id | Gap | Fix in |
|---|---|---|
| G1 | Required checks on GitHub lack `rust (Linux)`, `ui-gpui (Linux)`, `gpui-window (Linux)`, `app (macOS)`. Read live from `rules/branches/main`: nine old names only. A red Rust or GPUI job does not stop auto-merge | owner, section 5 |
| G2 | Clippy never reads macOS-only code: `kira-app/src/macos.rs` and the `#[cfg(target_os = "macos")]` items of its `lib.rs`. `package-app.sh` compiles them without lints | N3 |
| G3 | No job starts the packaged app. `package-smoke.sh` runs by hand only, so the bundle first starts in the release run | N4 |
| G4 | `gpui-window` names its five spec files. A sixth would run nowhere | N2 |
| G5 | `cache-warm.yml` macOS list is behind `pr.yml`: no `internal/fswatch`, `internal/fileservice`, `internal/configfs`, `ade`, `flows/adeflow`, nor `imageclip` with its tag | N5 |
| G6 | `gpui-window` compiles the backend with no Go cache | N2 |
| G7 | Committed GPUI look baseline has no CI step, and no dump is committed yet (P968 packet A2) | Part 2 |
| G8 | `docs/DEV_ENVIRONMENT.md` ("Running the sidecar") and `package-app.sh` say tag `server` needs no GTK. False at compile time while Wails is linked (F2) | N6 |

P968 section 9.3 says phone specs have no CI job. Outdated: `ui-extra` runs them since `7881916c4d`. P968 also drops
`ui-extra` whole; it must keep it for the phone (section 3).

## 2. Part 1: lands now

One writer, one stream. `pr.yml` is one file and every item touches it.

- **N1, moot since `211e725537`: the separate-commit rule and `PER_COMMIT_EXEMPT` are gone. Text below is the record.**
  Unblock `conventions` (F1). Not the writer's call. Both commits need their spec diffs read, then the owner's
  decision (section 5): add them to `PER_COMMIT_EXEMPT` as was done for four earlier ones. `specLock.ts` is itself locked: own
  commit, with its lock row and nothing else. Do this last before the PR as well: run `conventions` with the PR's base and
  collect any newer hit in one go. To stop new ones, each join exports `KIRA_CHECK_BASE` as the chapter tip and runs
  `lint:rules` before landing, as `check-pipeline.md` already asks.
- **N2, `gpui-window`.** Setup gets `gtk: "true"`, `go-cache: rust`, `cache-save: "false"`. `cache-warm.yml` job `go-rust` already
  builds this backend with this tag into that cache; one saver stays one saver. Replace the five file names with the directory:
  `bun test ./apps/kira-space-gpui/specs`. Bun takes `*.spec.ts` only; `specs/look` holds none.
- **N3, clippy on macOS (G2).** New last step of `app (macOS)`:
  `sh scripts/cargo.sh lint --locked --all-targets --all-features -p kira-app@0.0.0`. The workspace wrapper lints every member in
  `kira-app`'s graph, so all shipped crates are read. Not `--workspace`: examples and `kira-testhost` have Linux-only parts. Same split
  as `lint:go`, which runs on both systems for tagged files. Job limit 45 to 60 minutes. First run: code never linted on
  a Mac may show findings; fix them, no allow.
- **N4, packaged app starts (G3).** New job `app-stage (Linux)`: setup with `bindings: "false"`, `gtk: "true"`; rust action;
  `ci-apt-install.sh xdotool`; `package-app.sh --stage`; `package-smoke.sh`; `verify:packaging`, which reads the stage bundle when
  present. 45 minutes; the local stage took 743 s with part of the dependencies cached. Own job: a release build beside the
  debug builds of another job costs disk and time.
- **N5, `cache-warm.yml`.** Bring the macOS list level with `pr.yml`, `imageclip` with `-tags imagecliptest`. Add `app-stage` to
  the `cargo` matrix.
- **N6, docs.** `docs/PACKAGING.md` §7: job table and required list gain `app-stage (Linux)`. `check-pipeline.md` CI row: macOS clippy
  and packaged start. `gpui-testing.md`: line naming the five window specs becomes "every spec in `specs/`". Fix the two GTK
  sentences (G8). `P969-ci-checks.md`: correct the table from section 1.
- **N7, limits.** `checks (Linux)` 20 to 30 minutes. Last green run took 6 min 42 s before Go lint, nested lint, Go dead code, crate
  licences and the spec-lock walk were added. `conventions` alone took 102 s on this loaded box and grows per lock commit.

`rust (Linux)` and `ui-gpui-shard` stay as they are; no measured reason to change them yet (section 4).

Commits: N2; N3 and N4 with their N5 and N6 lines; N5 list; N7. N1 separate, by the harness owner.

### Overlap

| File | Part 1 edit | Other editor |
|---|---|---|
| `.github/workflows/pr.yml` | N2, N3, N4, N7 | P968 packets C to E, later |
| `.github/workflows/cache-warm.yml` | N5 | P968, later |
| `docs/PACKAGING.md`, `docs/architecture/*.md`, `docs/DEV_ENVIRONMENT.md` | N6, single lines | P970, P967 packet D; additive hunks |
| `scripts/package-app.sh` | N6, one comment | P967; tell its owner |
| `scripts/checks/specLock.ts`, one lock file | N1 | harness owner only |

Not touched: `.github/actions/setup` and `release.yml` (P967 packet D), `package.json`.

## 3. Part 2: after P968 packet D

One writer. Start gate: P968 packets B, C and D landed; pending list empty (it is, at `1448cc3f0b`); A2 dumps committed.
Runs beside P968 packet E: E touches no `.github` file, Part 2 touches nothing else but the docs named below.
Done-when needs E's final tree, so the last read happens after E lands.

P968 deletes a job or step in the commit that removes its subject (`P968.md` 9.3). Part 2 checks that nothing is left and
gives the final shape. Jobs today, 21 ids in `pr.yml`:

| Job | P968 leaves | Part 2 does |
|---|---|---|
| `ui-shard` (web, 10), `ui-gpui` aggregate | gone (C) | check |
| `ui (Linux)` | aggregate over `ui-gpui-shard` (C) | rename the shard job to `ui (Linux, shard n/4)`, ids level |
| `ui-extra (Linux)` | phone build, `mobile-ios`, `mobile-insecure` (C) | limit 20 to what a run needs, after the first run |
| `visual (Linux)` | rust action, committed look (C) | prove "every listed state drawn": `compare.ts --baseline` without `--drawn`; add to `cargo` matrix |
| `site shots (Linux)` | own job, phone in WebKit, app on `kira-testhost`; no bindings (B) | add to `cargo` matrix of `cache-warm.yml`, missing today |
| `rust`, `gpui-window`, `app-stage`, `test-matrix-group`, `db-compat-extreme`, `go-containers` | no `gtk`, no `bindings` (B) | confirm: `go list -deps -tags server` shows no `pkg-config` |
| `gpui-window (Linux)` | runs the directory `./apps/kira-space-gpui/specs`; prebuilds `windows` and `kira-testhost` | keep both: `windows.spec.ts` uses the example |
| `checks (macOS)`, `checks (Linux)`, `go-shard` | phone build in place of the desktop one (D) | step names that explain `frontend/dist`; Darwin list: `internal/{secrets,metrics,fswatch,fileservice,configfs}`, `localauth`, `gitclient`, `datagrip`, `imageclip`, `ade`, `flows/adeflow` still have darwin files; `metrics` text names WebKit no more |
| `checks (Linux)` | look self-check, browserless (C) | keep once: `phase-check.sh` holds the local call |
| `app (macOS)`, `go-split`, `go`, `test-matrix`, `db-compat` | unchanged | unchanged |
| `cache-warm.yml` | Wails and GTK inputs gone (B), browser sets shrunk (C) | matrix equals the ids of jobs with the rust action; caches equal the keys `pr.yml` reads |
| `pages.yml`, `release.yml` | inputs gone (B), key paths (D) | key covers every input of a shot: `crates/**`, `frontend/mobile/**`, `src/ade/v2/**`, `packages/{theme,workbench,shared,git-ipc}/**` |
| setup action | `bindings`, `gtk`, `visual-fonts` gone | check: no caller passes a removed input |

Three names are kept on purpose. A required check that no job reports blocks the merge for good, and P968 lands on the same
PR that must merge. With `ui`, `ui-extra` and `visual` reused, no required name disappears, so the owner only adds names and
never has to time a removal. This replaces the last line of `P969-ci-checks.md`.

Then docs: `PACKAGING.md` §7 table and list (gains `site shots (Linux)`, loses `ui-gpui (Linux)`), `check-pipeline.md` CI row, `known-open-items.md`
("Two suites have no CI job": `e2e-real` went with P968, the flow suite stays), `P969-ci-checks.md` content that section 1 replaces.

Reuse: section 6. Part 2 adds no script, module or guard; look runs through `scripts/test-ui-gpui.sh` and `compare.ts`.

| File | Part 2 | Others at that time |
|---|---|---|
| `.github/**` | owner | nobody (E excluded) |
| `docs/PACKAGING.md`, `docs/architecture/{check-pipeline,known-open-items}.md` | named rows | P970 (b) starts after; E writes no prose there |

Checks: YAML parses, no `needs` names a missing job, `lint:docs`, `lint:rules`. No compile, no dispatch without the owner's yes.

## 4. Harness, runners, caches

- **Runner.** `ubuntu-24.04`, lavapipe, Xvfb and fonts from the rust action are enough. No GPU runner. `gpui-window` adds `openbox vim less tmux`.
- **Target dir is not cached.** It is over the 10 GB repo limit in practice (32 GB debug here, over several worktrees). So each of the
  eight cargo legs builds cold. No sccache or remote cache: `check-pipeline.md` "Not done".
- **Cargo downloads.** One entry per job id, warmed by `cache-warm.yml`. New jobs need a matrix row there. First PR run starts cold:
  warm runs on `main` only after merge.
- **Disk, first run.** `rust (Linux)` holds clippy metadata, a full test build and Go output. Dev profile has `debug = false`, so it may
  fit. Read `df` from the job; if it runs out, drop preinstalled SDKs in the rust action, once for all Linux cargo jobs.
- **Time, first run.** Limits: `rust` 60, `ui-gpui-shard` 45, `gpui-window` 60. Rule from `P963.md` stands: split `rust` into lint and test
  jobs only when a cold run passes 40 minutes. `rust-check.sh --quick` is the lint half; the test half needs one new mode there.
  Shards: go to 6 when the slowest passes 30 minutes. Build once and share the test host only when builds, not specs, dominate:
  it adds a `needs` step, so wall time gets no better.
- **Shared queue.** The last green run had jobs waiting 2 to 5 minutes for a runner. Part 1 adds one job; P968 removes ten.
- **Retries.** GPUI config keeps `retries: 0`. The host runs on virtual time, so a flaky spec is a defect. Specs with real-millisecond
  limits (`console-large-result.spec.ts`, not `@web`) share the machine with other workers. If they fail there, run the titles
  `playwright.config.ts` lists as wall-clock in a step of their own with one worker. No raised limit, no skip.
- **Failure output.** `ui-gpui-shard` uploads its results. `gpui-window` prints the mark tree on a timeout, which is enough.
- **Look compare and benches on demand (asked in `P965.md`).** Look: covered by `visual` in Part 2, on every PR. Benches: declined.
  Frame times on shared software rendering prove nothing; `bench-gpui.sh` stays local.

## 5. Owner steps

1. Moot: N1's rule is gone.
2. Before the chapter PR opens (owner said this is theirs), add to the "Protected branches" ruleset: `rust (Linux)`, `gpui-window (Linux)`,
   `app (macOS)`, `app-stage (Linux)`, `site shots (Linux)`. Not `ui-gpui (Linux)`: P968 packet C folds it into `ui (Linux)`.
   Remove nothing.
3. Optional: allow one `workflow_dispatch` of `pr.yml` on the chapter branch after Part 1. It proves F2, disk and time early. The
   migration plan forbids dispatch this chapter; without a yes, the first proof is the PR and its fix loop.

## 6. Reuse search

`primitives.md` read; `codegraph_explore` run per helper; `families.ts` scanned for a workflow or check-script family: none.

| Need | Hits | Verdict |
|---|---|---|
| Rust checks in one call | `scripts/rust-check.sh` | Used as is. A test-only mode goes there if the split comes, never a second script |
| macOS clippy | `scripts/cargo.sh lint`; row "Compile gate" (`scripts/build-gate.sh`) | Used as is |
| Packaged app start | row "App package": `scripts/package-app.sh --stage`, `scripts/package-smoke.sh` | Used as is |
| Window specs | `specs/desktop.ts` `Stage`, `specs/cargo.ts` `buildCrate` and `binary` (codegraph) | Used as is; only the call changes |
| GPUI look in CI | row "Look compare": `specs/look/{baseline,compare,teardown}.ts`; `lookTeardown` compares when `KIRA_LOOK=baseline` | Used as is |
| Share floor and style | `gpuiStyle.ts` over `gpuiShare.ts` (`crateShare`, `floorExcess`) and `ratchet.ts` `runRatchet` | In `lint:rules` already; no new step |
| History rules | row "UI spec ratchet, lock and pending list": `specLock.ts` `checkBase`, `commitViolations`, `historyViolations`; `gpuiPending.ts` `pendingHits` | `PER_COMMIT_EXEMPT` gains rows; no code change |
| Darwin Go package list, held twice | `scripts/go-test-split.sh` | Does not fit: its groups must partition `go list ./...` (`--check`), and the darwin steps carry `-run` filters and a build tag. Two lists stay level by hand, as the comment in `cache-warm.yml` says |
| Setup, retry, apt | `.github/actions/{setup,rust}`, `scripts/retry.sh`, `scripts/ci-apt-install.sh` | Used as is |

No new script, module or primitive, so no new `primitives.md` row and no new family. No guard for "each hook check is in CI": the
two sides are shell and YAML with different scopes (touched against whole tree), and a text match would pass on a wrong flag.

## 7. Checks and done-when

Writer, Part 1: YAML parses, `sh -n` on touched scripts, `lint:docs`, `bun run lint:rules` with `KIRA_CHECK_BASE` as the merge base with
`main`. No compile. Prove F2's fix by reading: job sets `gtk: "true"`.

Part 1 is done when N1 to N7 are landed and `conventions` is green against the PR's base. Part 2 is done when:

- no workflow names a deleted script, project, path or input (grep each `run:` against `package.json` and the tree);
- section 1.2 re-read against the final `pr.yml`, every row still has a home;
- required names in `PACKAGING.md` §7 all exist as job names;
- docs are level.

Green CI itself is shown by the chapter PR, with fixes per run as `CLAUDE.md` "PR CI" says. Until then the row's Result says
"not proven by a run".
