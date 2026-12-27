# P969: CI plan

SPEC row: CI for the new UI (Rust checks, GPUI UI specs, macOS app build), `pr.yml` after the old UI is gone, and every
check that left the git hooks ends up in CI. Part 1 read against `9da9788c69`, 2026-12-25. Current coverage per check:
`P969-ci-checks.md`.

Two parts, same number, as split phases do (`P969 Part 1`, `P969 Part 2`):

- Part 1 is Done. Sections 1 and 2 are its record, old Vue UI still in the tree; their job names are of that time.
- Part 2 is open: section 3. Refreshed against `ca858d9ee5`, 2026-12-27: P968 packets B, C and D landed, E has not.

Method: workflow files, called scripts and `go list` read; two source-only checks run (`check-conventions` with the PR's
base, `lint:gpui-style`). Nothing built. No GPUI job has ever run in CI (last `pr.yml` run: v0.4.5, 2026-12-22). Items marked
"first run" are proven only there.

Job names now: UI specs run in one job, id `ui`, name `ui (Linux)`, no shards and no aggregate (`21886ba8a3`, `a69c09a527`).
`ui-gpui-shard`, `ui-gpui (Linux)` and `ui-shard` are gone.

## 1. Coverage before Part 1 (record)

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
| G1 | Open. Required checks on GitHub are nine old names, read live from `rules/branches/main` again on 2026-12-27. `ui (Linux)` and `visual (Linux)` are among them and now hold GPUI runs. A red `rust`, `gpui-window`, `app`, `app-stage` or `site shots` job does not stop auto-merge | owner, section 5 |
| G2 | Clippy never reads macOS-only code: `kira-app/src/macos.rs` and the `#[cfg(target_os = "macos")]` items of its `lib.rs`. `package-app.sh` compiles them without lints | N3 |
| G3 | No job starts the packaged app. `package-smoke.sh` runs by hand only, so the bundle first starts in the release run | N4 |
| G4 | `gpui-window` names its five spec files. A sixth would run nowhere | N2 |
| G5 | `cache-warm.yml` macOS list is behind `pr.yml`: no `internal/fswatch`, `internal/fileservice`, `internal/configfs`, `ade`, `flows/adeflow`, nor `imageclip` with its tag | N5 |
| G6 | `gpui-window` compiles the backend with no Go cache | N2 |
| G7 | Closed by P968: 195 dumps committed, `visual (Linux)` compares them. Left: a state no spec draws passes (M1) | Part 2 |
| G8 | `docs/DEV_ENVIRONMENT.md` ("Running the sidecar") and `package-app.sh` say tag `server` needs no GTK. False at compile time while Wails is linked (F2) | N6 |

## 2. Part 1: landed (record)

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

## 3. Part 2: final job shapes

One writer, no streams: `pr.yml` is one file. Start gate is met at `ca858d9ee5`: packets B, C and D landed, pending list empty,
195 dumps committed. Runs beside P968 packet E, which touches no `.github` file. M6 waits for E's final tree, so the
row turns Done after E.

### 3.1 Jobs now

18 job ids in `pr.yml`. P968 left each workflow truthful; no `run:` line names a deleted script, and no caller passes a removed
setup input. Part 2 changes only what the last column names.

| Job | State | Part 2 |
|---|---|---|
| `ui (Linux)` | One job: rust action, `scripts/test-ui-gpui.sh`, limit 45 | none. No matrix, no aggregate: the job itself reports the required name |
| `visual (Linux)` | rust action, `test:visual`: 52 specs against 195 dumps | M1, M2 |
| `site shots (Linux)` | rust action, WebKit for the phone shots, app shots on `kira-testhost` | M2 |
| `ui-extra (Linux)` | phone only: `build:mobile`, `mobile-ios`, `mobile-insecure` | none. Limit stays 20 until a run is read |
| `gpui-window (Linux)` | every spec in `apps/kira-space-gpui/specs`, 8 files; prebuilds `windows` and `kira-testhost` | none. `windows.spec.ts` still drives the example |
| `checks (Linux)` | look compare self-check here, no browser | none |
| `checks (macOS)`, `go-shard`, `go-containers` | phone page build or placeholder | M3 |
| `rust`, `app (macOS)`, `app-stage`, `go-split`, `go`, `test-matrix*`, `db-compat*` | no GTK, no bindings | none |

Three names are kept on purpose: `ui`, `ui-extra`, `visual`. A required check that no job reports blocks the merge for good. So
the owner only adds names, never times a removal.

`ui`, `visual` and `site shots` each build the same test host. Folding the look run and shots into `ui` saves two builds but
drops a required name and hides which part is red. Not done.

### 3.2 Work

- **M1, every listed state is drawn.** `lookTeardown` always passes `--drawn`, so `test:visual` checks only states the run drew. A
  state whose `look(...)` call is deleted passes. Add a step to `visual (Linux)` after `bun run test:visual`:
  `bun apps/kira-space-gpui/specs/look/compare.ts --baseline`. It reads the dumps that run left in
  `node_modules/.cache/kira-look` and fails on a listed or committed state without a dump. `states.ts` and `__gpui__` hold
  the same 195 names today. No new mode, no env variable: with `KIRA_LOOK` unset the call compares, never rewrites.
  Add `node_modules/.cache/kira-look/baseline.md` to that job's failure upload: the log prints 40 differences, the report all.
- **M2, one cargo download entry for the test host.** `visual` and `site-shots` use the rust action, but the `cargo` matrix of
  `cache-warm.yml` has no row for them. They fetch the same crates as `ui`. Pass `cache: ui` to the rust action in both, and in
  `pages.yml` job `build`, which has the same gap. No new matrix row: two more equal entries would eat the 10 GB repo limit.
  Fix the two comments that say one entry per job (`cache-warm.yml` `cargo`, rust action key).
- **M3, stale step text.** Two step names in `pr.yml` (`checks`, `go-shard`) and one in `go-containers` say the root main package
  embeds `frontend/dist-mobile`. No root main package is left; `apps/kira-space/frontend/mobileassets.go` embeds it. Reword.
- **M4, `pages.yml` shot key.** Every path it names exists. It misses two inputs of a shot: `apps/kira-space-gpui/Cargo.toml` and
  `.github/actions/rust/action.yml` (GPU driver version comes from its packages). Add both. The last read also found
  `apps/kira-space-gpui/harness/**` (`kira-testhost` builds it) and the `tests/visual/support` and `tests/mobile` fixtures the
  shot specs import: added.
- **M5, docs.** Named rows only, table below.
- **M6, last read, after E lands.** Section 7 list against the final tree.

Confirmed, no work: macOS package lists of `pr.yml` and `cache-warm.yml` are level; Playwright cache keys match; no `#cgo pkg-config`
line and no Wails line in either `go.mod`, so no job needs GTK headers.

### 3.3 Files

| File | Edit | Others at that time |
|---|---|---|
| `.github/workflows/{pr,cache-warm,pages}.yml`, `.github/actions/rust/action.yml` | M1 to M4 | nobody (E excluded) |
| `docs/PACKAGING.md` §7 | job table: `ui-extra` (phone only), `visual` (GPUI look, `ubuntu-24.04`), `checks (Linux)` (self-check), `checks (macOS)`, `go-containers` (no bindings); required list gains `site shots (Linux)`; cache paragraph loses `wails3` and bindings, gains Go kinds `rust` and `macos-app`, cargo entries, four image bundles | P970 B4 rewrites the file after this row is Done |
| `docs/architecture/check-pipeline.md` | CI row: "UI specs on both drivers" becomes "UI specs, committed look"; add site shots | P970, after |
| `docs/architecture/known-open-items.md` | "Two suites have no CI job": `e2e-real` is gone, the flow suite stays. "Visual baselines are recorded in the dev sandbox": PNGs are gone, delete | P970 B2, after |
| `docs/v0.4.6/plans/P969-ci-checks.md` | level with the final jobs | nobody |

Not touched: E's files (dead-code targets, `scripts/uiaudit`, baselines, `P968.md`), `package.json`, `scripts/**`. For E, script
leftover: comment in `scripts/phase-check.sh` says the look self-check needs a browser; it does not.

Commits: M1; M2 with M4; M3; M5.

## 4. Harness, runners, caches

- **Runner.** `ubuntu-24.04`, lavapipe and Xvfb from the rust action are enough. No GPU runner. `gpui-window` adds `openbox vim less tmux
  dbus-daemon`. App fonts are embedded in `kira-ui`.
- **Target dir is not cached.** It is over the 10 GB repo limit in practice (32 GB debug here, over several worktrees). So each of the
  seven cargo jobs (`rust`, `ui`, `visual`, `site-shots`, `gpui-window`, `app-stage`, `app-macos`) builds cold. No sccache or remote cache: `check-pipeline.md` "Not done".
- **Cargo downloads.** Entries `rust`, `ui`, `gpui-window`, `app-macos`, `app-stage`, warmed by `cache-warm.yml`. After M2 `ui` serves every
  job that builds only the test host. A job with another crate set needs a matrix row there. First PR run starts cold:
  warm runs on `main` only after merge.
- **Disk, first run.** `rust (Linux)` holds clippy metadata, a full test build and Go output. Dev profile has `debug = false`, so it may
  fit. Read `df` from the job; if it runs out, drop preinstalled SDKs in the rust action, once for all Linux cargo jobs.
- **Time, first run.** Limits: `rust` 60, `ui` 45, `visual` 45, `site shots` 45, `gpui-window` 60. Rule from `P963.md` stands: split `rust` into lint and test
  jobs only when a cold run passes 40 minutes. `rust-check.sh --quick` is the lint half; the test half needs one new mode there.
  `ui` stays one job: the suite takes about 8 minutes on 4 cores (`21886ba8a3`), so shards mostly repeat the build. Read build and
  spec time from the first run. Shard again only when specs alone pass 30 minutes; the shard job then needs another name and an
  aggregate named `ui (Linux)`.
- **Shared queue.** The last green run had jobs waiting 2 to 5 minutes for a runner. P968 and the single `ui` job
  removed 14 legs; Part 1 added one.
- **Retries.** GPUI config keeps `retries: 0`; `site shots` passes `--retries=1`. The host runs on virtual time, so a flaky spec is a
  defect. Specs with real-millisecond limits share the machine with other workers: `studio/console-large-result.spec.ts` and
  `studio/slick-grid.spec.ts`, through `tests/ui/support/freezeProbe.ts`. If they fail there, run those two files in a second step of
  `ui (Linux)` with `--workers=1` and leave them out of the first. `terminal.spec.ts` in `gpui-window` has a 100 ms limit too and read 112 ms once
  locally (SPEC, P972 Result). No raised limit, no skip.
- **Look dumps, first run.** Made on Ubuntu 24.04 with lavapipe, as the runner. A difference there is read before any
  dump is rewritten.
- **Failure output.** `ui`, `visual`, `site-shots` and `ui-extra` upload their results. `gpui-window` prints the mark tree on a timeout, which is
  enough.
- **Look compare and benches on demand (asked in `P965.md`).** Look: `visual (Linux)`, on every PR. Benches: declined.
  Frame times on shared software rendering prove nothing; `bench-gpui.sh` stays local.

## 5. Owner steps

1. Moot: N1's rule is gone.
2. Before the chapter PR opens (owner said this is theirs), add to the "Protected branches" ruleset: `rust (Linux)`, `gpui-window (Linux)`,
   `app (macOS)`, `app-stage (Linux)`, `site shots (Linux)`. Remove nothing: the nine names there all still report. Never add
   `ui-gpui (Linux)`: no job has that name.
3. Optional: allow one `workflow_dispatch` of `pr.yml` on the chapter branch after Part 2. It proves the job shapes, disk and time early. The
   migration plan forbids dispatch this chapter; without a yes, the first proof is the PR and its fix loop.

## 6. Reuse search

`primitives.md` read; `codegraph_explore` run on the look compare, spec helpers and lint members at `ca858d9ee5`; `families.ts` scanned
for a workflow, cache or check-script family: none.

Part 2:

| Need | Hits | Verdict |
|---|---|---|
| Fail on a listed state nobody drew (M1) | row "Look compare"; `specs/look/baseline.ts` `runBaseline` (`drawn` false takes `STATES`, dumped and committed names), `hold` reports each missing side; `teardown.ts` `lookTeardown` passes `--drawn` (codegraph) | Used as is through `compare.ts --baseline`. `--drawn` stays in the teardown: a local run of one spec needs it |
| Look compare still finds seeded breaks | `specs/look/selfCheck.ts` `selfCheck`, baseline mode included (codegraph) | Runs in `checks (Linux)` already |
| Test host build and run | row "GPUI test host"; `scripts/test-ui-gpui.sh`, `scripts/screenshots.sh` | Used as is, one script for `ui`, `visual` and app shots |
| Shared cargo cache entry (M2) | `cache` input of `.github/actions/rust`; `release.yml` already passes `cache: app-macos` | Used as is. No second cache step |
| Window specs | `specs/cargo.ts` `buildCrate` and `binary`, `specs/desktop.ts` `Stage` (codegraph) | Used as is |
| Guard: workflow names against scripts and required list | `scripts/lint-rules.ts` `MEMBERS`, `scripts/checks/hooks.spec.ts` (codegraph): neither reads workflows | Not added. A deleted script fails its own job; the required list lives on GitHub. M6 greps once |

Part 1, still true:

| Need | Hits | Verdict |
|---|---|---|
| Rust checks in one call | `scripts/rust-check.sh` | Used as is. A test-only mode goes there if the split comes, never a second script |
| macOS clippy | `scripts/cargo.sh lint`; row "Compile gate" (`scripts/build-gate.sh`) | Used as is |
| Packaged app start | row "App package": `scripts/package-app.sh --stage`, `scripts/package-smoke.sh` | Used as is |
| Share floor and style | `gpuiStyle.ts` over `gpuiShare.ts` and `ratchet.ts` `runRatchet` | In `lint:rules` already; no new step |
| History rules | row "UI spec ratchet, lock and pending list": `specLock.ts`, `gpuiPending.ts` | In `conventions` already |
| Darwin Go package list, held twice | `scripts/go-test-split.sh` | Does not fit: its groups must partition `go list ./...` (`--check`), and the darwin steps carry `-run` filters and a build tag. Two lists stay level by hand, as the comment in `cache-warm.yml` says |
| Setup, retry, apt | `.github/actions/{setup,rust}`, `scripts/retry.sh`, `scripts/ci-apt-install.sh` | Used as is |

No new script, module or primitive, so no new `primitives.md` row and no new family. No guard for "each hook check is in CI": the
two sides are shell and YAML with different scopes (touched against whole tree), and a text match would pass on a wrong flag.

## 7. Checks and done-when

Part 1: done, see `SPEC.md`.

Writer, Part 2: YAML parses, no `needs` names a missing job, `lint:docs`, `bun run lint:rules` with `KIRA_CHECK_BASE` as the merge base
with `main`. No compile, no dispatch without the owner's yes.

Seeded break for M1, no build: write `{}` to `gpui/<listed state>.json` of an empty directory, run
`compare.ts --baseline --dir <directory> --only '^<other listed state>$'`. It must exit 1 with `no run dump`. With `--drawn` the
same call does not name that state.

Part 2 is done when, on the tree after P968 packet E:

- no workflow names a deleted script, project, path or input (each `run:` against `package.json` and the tree);
- every row of `P969-ci-checks.md` has a job and step in the final `pr.yml`;
- each rust action call uses a `cache` name the `cargo` matrix warms;
- required names in `PACKAGING.md` §7 all exist as job names;
- docs of 3.3 are level.

Green CI itself is shown by the chapter PR, with fixes per run as `CLAUDE.md` "PR CI" says. Until then the row's Result says
"not proven by a run".
