# v0.3.31

Chapter v0.3.31, branch `chapter/v0.3.31`, tag `v0.3.31`. First phase `P838` (highest phase: `P837`,
chapter v0.3.30 close). Starts from `main` at v0.3.30 (`f4a76a6f0`).

Owner request 2026-12-08: codebase-wide quality checks. Add the checks in one phase, run them, then fix
what they find in follow-up phases (split by finding group; rows added after the P838 findings, numbering
stays in table order). Phases run in table order unless the owner batches them.

| # | Phase | Status |
|---|-------|--------|
| P838 Part 1: check suite core, TODO/skip guard, Go dead code, vulnerability audits | Shared lower-only baseline core (moved out of `scripts/dedup/ratchet.ts`), TODO/FIXME and test-skip guard (`lint:skips`), whole-program Go `deadcode` (`lint:dead:go`), Go and JS vulnerability audits (`audit:go` via `govulncheck`, `audit:js` via `bun audit`); each runs on the whole tree with a baseline, wired per plan (network checks in PR CI and on demand). Findings go to `plans/P838-findings.md`. No fixes beyond what a check needs to run. Net about 650 code lines, about 1,100 with JSON baselines. Plan `plans/P838.md`. | Done |
| P838 Part 2: licence check (Go and JS) | `lint:licenses`: `go-licenses` for Go and a lockfile reader with `spdx-expression-parse` for JS, against the fully-open-source rule, plus a reviewed `direct` list (a new direct dependency forces a review). Owner decision 2026-12-08: for every copyleft or restricted dependency the check flags (MPL-2.0, EPL, GPL, LGPL, OFL, CC-BY: today `go-sql-driver/mysql`, `golang-lru/v2`, `lightningcss`, `elkjs`, the `mariadb` driver, fonts and data), the findings evaluate permissive alternatives (MIT, Apache-2.0, BSD, ISC) of similar capability and popularity: capability gaps, download or star counts, maintenance, migration size and risk, and whether the dependency is build-time only or shipped. Replacement phases follow the findings. About 580 lines. Plan `plans/P838.md` Part 2. | Done |
| P838 Part 3: dependency boundaries and TS import cycles | `lint:deps` and `lint:cycles` with dependency-cruiser (all 11 `biome.json` import-boundary overrides ported, since some are dead; fixes the one real violation `GrpcRequestView.vue:46`), Go depguard rules in `.golangci.yml`; completes the findings file with ranked fix groups and owner-decision items. About 820 lines. Plan `plans/P838.md` Part 3. | Done |

### P838 Part 1 Result

Commits (base `9ba0e2dbe`): `3cbfed6cf` ratchet core, `f72c188cd` skips, `67411d8fc` dead code,
`7a10ddb41` audits, `3e669c094` hooks and CI, `c0cf9e819` docs and findings, `d8547669f` reuse
`runCmd` (the first `lint:dup` run flagged a duplicate spawn helper in `gotool.ts`).

Net: +873 / -86 lines over the part's files (`git diff --numstat 9ba0e2dbe`, excluding SPEC and
`plans/P838.md`). Split: code and wiring +666 / -68, JSON baselines +153, docs and findings +54 /
-18 (rounded, includes the findings file).

Files: `scripts/checks/{ratchet,ratchet.spec,gotool,skips,skips.spec,deadcode,govuln,jsaudit}.ts`,
`scripts/checks/baselines/{skips,deadgo,govuln,jsaudit}.json`, `scripts/dedup/{ratchet,ratchet.spec,
config}.ts`, `knip.json`, `package.json`, `go.mod`, `go.sum`, `.githooks/pre-push`,
`.github/workflows/pr.yml`, `docs/DEV_ENVIRONMENT.md`, `docs/architecture/{testing,
known-open-items}.md`, `plans/P838-findings.md`.

Checks run, real counts (detail in `plans/P838-findings.md`):

- `lint:dup` unchanged: within baseline (4.6 to 5.9 s), `baseline.json` untouched.
- `lint:skips`: 0 hard-fail, 0 TODO outside 4 allow-listed files, 29 TS runtime skips in 9 files,
  87 Go skips in 61 files (baseline 70 keys), 0.4 s.
- `lint:dead:go`: linux 43, darwin-purego 37, intersection 37 in 25 files (baseline 37 keys);
  nested module 0; 729 without `-test`; about 50 s.
- `audit:go`: 1 called OSV `GO-2026-6859` in root-linux and root-darwin (baseline 2 keys), nested
  0 called; about 66 to 78 s.
- `audit:js`: 24 advisories in 11 packages (baseline 24 keys); 0.2 s.
- `typecheck`, `lint` (pre-commit ran it on every commit), `lint:dead` (knip), `bun test
  scripts/checks scripts/dedup` (31 pass), `go build ./...`: green.
- Proof runs (deliberate violation, then clean rerun) for every check: findings "Proof runs".

Deviations from the plan:

- TS runtime skips measured 29 (plan 18): `heap-ram.spec.ts` holds 21, not 9. Go 87 (plan 88; the
  88th was a commented `t.Skip`).
- `deadcode.ts` and `govuln.ts` run their OS and module passes in sequence, not in parallel: three
  parallel type-checks were OOM-killed in the sandbox.
- `package.json` also carries the `test:unit` entry for `scripts/checks` (group 1) and the
  `lint:all` addition of `lint:dead:go` (group 4), not only the group pathspecs listed.
- `scripts/dedup/config.ts` gained an `env` option on `runCmd` (follow-up commit `d8547669f`) so
  `gotool.ts` reuses it.
- `lint:skips` allow-list also holds its own `skips.ts` and `skips.spec.ts` (marker words in
  patterns and cases).
- `lint:skips` ratchets also `test.skipIf(` and `testInfo.skip(` as runtime skips (none present).
- Not done, belongs to Parts 2 and 3: `lint:all` additions `lint:cycles` and `lint:licenses`,
  their hook and CI steps, `overview.md` and `ui.md` edits.

### P838 Part 2 Result

Commits (base `709dd52e0`): `2b6f544b4` licence check, `a22795fd0` hooks and CI, `f6148b742` and
`cb30886c5` docs and findings, `d1afca57e` rename (the first `lint:dup` run flagged a helper named
`glob` against the `path-glob` family).

Net: +1,110 / -6 lines (`git diff --numstat 709dd52e0`, before this SPEC edit). Code and wiring
about 360, `licensePolicy.json` 529 (formatted, 162 `direct` entries), baseline 17, findings and docs
about 200.

Checks run: `lint:licenses` 7 to 8 s, within baseline (12 keys: 2 Go, 10 JS); 1130 JS packages and
182 Go library lines (root) read; 90 JS and 70 Go direct dependencies seeded `baseline`. `lint:dup`
within baseline, `lint:dead` (knip), `lint`, `typecheck` (pre-commit), `bun run test:unit` (2050
pass). Proof runs: findings "Part 2 proof runs".

Findings: "Licence alternatives" in `plans/P838-findings.md` (per dependency: shipped or build-time,
call sites, permissive candidates, gaps, migration, recommendation). Replace: `golang-lru/v2`
(ttlcache) and `mariadb` (mysql2). Keep: `go-sql-driver/mysql` (spike go-mysql-org only on request),
`lightningcss`, `elkjs`, fonts, codicons, sharp-libvips, `spdx-exceptions`; `NOTICES.md` sections
missing for the shipped MPL, EPL and OFL ones.

Deviations: `lint:licenses` is in the pre-push full-run branch only (any lockfile, `package.json`,
`go.mod` or `go.sum` change already forces the full run through `hook-scope.sh`); no `overview.md`
edit (no check list there). JS reader walks bun's `.bun/` store, so it sees 1130 packages (plan
1101). `khroma` has no `license` field (plan said `MIT*`): `packages` override, MIT file verified.

### P838 Part 3 Result

Commits (base `0fb31edd3`): `631ad49f1` move `useSeenSaved` to `views/shared/request/`, `5ffcbb6f2`
dependency-cruiser boundaries replace Biome import rules, `a167140cd` cycle baseline, `6e3cbd225`
depguard, `9f0616a5e` hooks and CI, `d68b67709` docs and findings.

Net: +604 / -358 lines (`git diff --numstat 0fb31edd3`, before this SPEC edit), net +246 against the
plan's 820. `biome.json` -285, `.dependency-cruiser.json` +266, `deps.ts` +102, baselines +30,
`bun.lock` +95 / -28, docs and findings +65.

Checks: `lint:deps` 4.1 to 4.9 s, 22 rules (17 ported from the 12 Biome overrides, 4 new, plus
`no-circular`), 0 violations after the move, baseline empty. `lint:cycles` 6.0 s, 49 cycles: 28
shadcn-vue barrel cycles exempt by rule (owner item 1, default), 21 baselined. depguard: 2 rules,
0 issues. Proof runs in the findings "Part 3 proof runs" (new boundary import, new cycle, depguard
violation, `--update` refusing a raise). UI specs `api-request-conflict`, `grpc-request-conflict`,
`grpc-request` 27 passed after the move; `lint`, typecheck, `lint:dup`, knip, `lint:go` clean.

Findings complete: 12 ranked fix groups plus the landed move, 7 owner items with defaults chosen
(exempt barrels; Part 2 licence recommendations; accept direct-dependency baseline; override dompurify
and accept dev-only advisories; fail on high and critical in PR CI; keep result-dependent skips; no
macOS CI run, open item). Fix phases follow as new rows.

Deviations: Biome held 12 `noRestrictedImports` overrides, not 11. The seam rule also allows
`packages/workbench/src/bridge/` and `repo/git/graphStream.ts` (plan listed neither). The DB-driver
rule covers every package but `db-fixtures` (a probe showed `packages/*/src` skipped `packages/shared`).
The `useSeenSaved` fix landed; no boundary violation remains. Commit order: cycle baseline and depguard
landed before the boundaries commit (its first attempt failed the 100-column comment check).
| P839 | Dependency fixes (P838 findings groups 1-3, 5-7, 9, 12): Go toolchain 1.27.3 to 1.27.4 for GO-2026-6859 (`go.mod` in root and `apps/kira-space/tests/claude`, install scripts, CI pins); in-range JS upgrades (`bun audit fix`, 14 advisories in 6 packages incl. critical `cross-spawn`); audit threshold (PR CI fails on high and critical, reports moderate and low); blocked JS advisories (`dompurify` override for the renderer, nth-check, svgo, glob, minimatch override or baseline with a named reason); replace `hashicorp/golang-lru/v2` (MPL-2.0) with `jellydator/ttlcache/v3` (MIT; 6 files, 16 constructors, `internal/bytelru` as fallback); replace the `mariadb` devDependency (LGPL-2.1) with `mysql2` (MIT) in `packages/db-fixtures/support/mariadb.ts` (real MariaDB run goes to PR CI, Docker is unavailable here); `NOTICES.md` sections for go-sql-driver/mysql, elkjs, OFL-1.1 fonts; fix doc drift `docs/architecture/git.md:127`. Net about 235, risk low to medium. Plan `plans/P839.md`. | Not started |
| P840 Part 1: dead Go functions (group 4) | Remove the 37 dead Go functions `lint:dead:go` reports (all of `internal/workerproc`, `internal/layeringtest.Run`, 25 files; baseline to 0). Plan `plans/P840.md` (about 495 changed lines). | Not started |
| P840 Part 2: small TS cycles (group 8) | Break the 4 small TS import cycles (api-core `http/dynamic/catalog` and `generators`, `escape`, `substitute`, `transforms`; ade `adeReposUi` and `adeView`; studio `tree` and `schemaColumns`) and lower the cycle baseline. About 225 changed lines. Plan `plans/P840.md`. | Not started |
| P841 | Break the 17 app tab/workspace state cycles (group 10): `state/{tabs,workspace,coderepos,repoTabs,terminalTabs,tabKinds}`, `repo/git/*`, `repo/state/repoLinks`, `studio/state/tabKinds`; lower the cycle baseline. Net about 300 across 15 files, risk medium to high; splits into Part rows if the plan exceeds 600 changed lines. UI specs cover it (run once at phase end). Plan `plans/P841.md`. | Not started |
| P842 | Kira runner (owner decisions 2026-12-08: small runner plus SSH; the runner also holds agent processes on the desktop so Kira can restart and hot-update without stopping agents). Spike and options: `plans/remote-agent-spike.md` (architecture B). Scope: a small static Go daemon (`kira-runner`, Linux amd64/arm64 and macOS) that owns agent processes (interactive PTY and headless pipes), survives Kira restarts, lets Kira reattach, buffers hook events and replays them in order, and runs git and file operations on request; local mode over a `0600` unix socket on the desktop (hot update) and remote mode over SSH (`ssh host kira-runner --stdio`, supervised `ssh -R` for the Kira MCP and hook endpoints with `StreamLocalBindUnlink` and keepalives). Bootstrap on connect: probe `--version` and `uname -sm`, upload the matching binary to `~/.kira/runner/<version>/` with checksum verification, no root, start or attach; versioned protocol; a newer desktop installs side by side and never replaces a runner running agents. Fail-closed rules from the spike (MCP, approvals, `finish_step`; no silent proceed for hooks lost while unreachable). Owner defaults used until answered: Linux server accepted without a sandbox beyond permission flags, DB and exec tools stay on the desktop and fail closed while it is away, per-session Kira tokens may live on the server, worktrees and task folder live on the server for remote rows, OpenCode out of scope for the first slice, Linux runner build shipped. Tests (owner: stability proven by tests with injected faults): a fault-injection harness in the Go flow suite with seeded, reproducible chaos (network faults on the runner link: drop, delay, half-close, truncation, reorder, partition; kill -9 of runner, agent child and desktop client mid-stream; torn and partial writes and full disk on the event journal; slow consumer and backpressure; clock jumps; protocol version mismatch; duplicate and concurrent attach; leak checks for goroutines, descriptors and processes), Go fuzzing of the frame codec, a model-based test of session and replay state against a reference model, a soak run, plus the repo's split-at-IPC rule for the desktop surface (flow test and UI spec on the same scenario). Plan decides the Part split (expect: runner core and local hot update; fault-injection suite; SSH bootstrap and remote session; Kira-side integration and UI) and the library choices (name the licence of any fault-injection library, e.g. toxiproxy). Remote is per task (owner 2026-12-08): a task has a host (default Local) and its worktree, task folder and agent all live there; no virtual FS. The task folder goes through the existing `taskfiles/store.Store` interface (Stat, Read, List, WriteAtomic with version check, Remove, Rename): add a runner-backed `Store` beside `Local`, so Kira reads and writes task files over the runner link with the same atomic and version rules, and the agent edits the same files on the server directly. Plan decides whether the agent may also write the folder directly or only through the task tools, and how Kira sees agent edits (runner file watch events over the link, polling fallback), plus offline behavior (cached read-only view, writes refused). Credentialed ops on remote tasks (owner question 2026-12-08, defaults): DB and other exec tools run on the desktop through the forwarded MCP, so connection secrets never reach the server and the tools fail closed while the desktop is away. Git push, pull and fetch against a remote host run as Kira-mediated ops: the runner transfers objects to the desktop (fetch from the server worktree or a bundle) and the desktop's own git or `gh` pushes with its own credentials, so no token or key reaches the server and Kira never reads one; offline means the push waits and the UI shows it blocked. Seeding (owner question 2026-12-08): creating a remote task seeds the server from the desktop with the same pack protocol, no server credentials: the desktop pushes the task's base branch and its history to a repo on the server over the runner link (`git-receive-pack`), then the runner creates the worktree there. The first seed is the full base-branch history; later syncs send only new objects. Shallow seed (`--depth`) is a per-host option for big repos; a server-side clone from origin is an opt-in per host for servers with their own read access. Seeding runs as the named, visible `kira-git` step of the first agent run and reports its progress. Agent login (owner question 2026-12-08): your Kira login stays on the desktop; the agent CLI on the server holds its own login, because Kira never copies or reads a credential a driven CLI owns. Each host has a one-time `Sign in agent` step in host settings: Kira opens a terminal on the host through the runner and runs the CLI's own login there; Kira only probes the result (the DEV_ENVIRONMENT auth probe, run on the host) and shows `signed in` or `needs sign-in` on the host and blocks agent launch with that reason while it needs sign-in. An API key set in the server's own environment also counts. Plan verifies and documents the faster paths for the Claude Code CLI: the login URL and code flow works over the runner terminal (open the URL on the desktop browser, paste the code back), and a long-lived token the CLI itself issues (`claude setup-token`, read by the CLI from `CLAUDE_CODE_OAUTH_TOKEN`) can be placed once in the server's own environment file by the user in that terminal, never read or stored by Kira. The runner install step checks that the agent CLI is present on the host and reports it. Transparency (owner 2026-12-08): no hidden magic. On a remote task the agent's prompt states plainly which ops run on the server and which route through the desktop, and the routed ones are explicit commands on the agent's PATH (for example `kira-git push` and `kira-git pull`, thin aliases the runner installs; plain `git` stays server-local), each printing what it does step by step (mirror fetch, objects sent, remote push result, or `desktop offline, queued`) and exiting non-zero on failure, so the agent can inspect and verify (`kira-git status` shows the mirror, the queue and the last result). Same rule for every routed op (DB and exec tools, approvals): named, documented in the prompt, visible output, never silent. Transfer uses git's own pack protocol, never patches: the runner exposes `git-upload-pack` and `git-receive-pack` as framed streams, the desktop keeps a bare mirror per remote task, `git fetch` moves only missing objects as delta-compressed packs, then the desktop pushes from the mirror; pull is the reverse; `git bundle` stays a fallback; no new library (git CLI on the server). Local commits, branches and diffs run on the server with no credentials. SSH agent forwarding is an opt-in per host for agents that must push on their own, off by default. UI (owner question 2026-12-08, defaults): each agent row shows a location badge (Local, or host name) next to the existing status; a host has a connection state (connected, reconnecting, offline) shown in the title bar and on every row of that host; while offline the terminal stays readable with buffered output, ops routed over Kira (DB, approvals, `finish_step`) show as blocked with the reason, and on reconnect state replays and the badge clears; hosts are added and removed in settings (SSH target, runner version, install state); a new agent chooses its host in the launch dialog (default Local); the git and file panes for a remote row show a read-only notice until the Runner file and git seams land. Plan `plans/P842.md`. | Not started |
