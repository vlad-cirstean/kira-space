# Session 3: wire session (P963, then part of P969)

Three sessions share branch `chapter/v0.4.6`:

| Name | Session | Does | Writes only | Takes orders from |
|---|---|---|---|---|
| main | coordinator | P962 streams O, A, B, G; all orders | `P962-sessions.md`, this file, `requests-P962.md`, `SPEC.md` | owner |
| helper (session 2) | P962 helper | P962 streams D, C, F, E | `P962-sessions-helper.md`, `requests-P962-helper.md` | `## Orders` in `P962-sessions.md` |
| wire (session 3) | this file | P963, then P969 Rust checks | `P963-wire-status.md`, `requests-P963-wire.md` | `## Orders` in this file |

Message isolation: helper never reads or answers session 3 files. Wire never reads or answers helper files or
`## Orders` in `P962-sessions.md`. Every cross-session need goes through main.

## Scope

1. P963 (`SPEC.md` row). Own Opus planner writes `plans/P963.md` first, then writers, review, fixes.
2. P969, only what runs without the old UI's removal: Rust checks and the macOS build job (`P969-ci-checks.md`).
   Row stays Open. No PR, so CI itself stays unverified: run the same commands locally and say so.

## Queue

Keep 2 agents busy, as `P962-sessions-speed.md` says. When an item waits, start the next. Never edit what another session holds.

1. P963: plan, writers, review, fixes.
2. P961 closing check: `bun run check:phase` against the P961 start commit, on your machine. Fix Go and script failures; file the rest in your requests file.
3. P969 Rust checks and macOS build job.
4. P967 packaging and updater: Opus plan, then build scripts and packaging. Shell UI changes go through requests. The owner Mac check stays open.
5. Opus plans for P964, then P965, once `## Orders` says stream O has landed.

## Ownership

- Wire owns: the Go code of `apps/kira-space` (`internal`, `cmd`, root `*.go`, `genwire`; not `tests/ui`), `apps/kira-space-gpui/crates/kira-wire`, `.github/workflows`
  for P969. Main and helper do not edit these from now.
- Any other file (GPUI crates, specs, `tests/support`, `scripts/`, manifests, `primitives.md`): file a request in
  `requests-P963-wire.md`. Exception: a manifest line or `scripts/` file only your phase needs, named in your status.
- A change that breaks a porting stream's build (type made optional, field renamed): do not push it. File it, keep it
  on a local branch, wait for `## Orders`.

## Git

- Work and push on `chapter/v0.4.6` only. Never `claude/*`. No PR, merge or tag.
- Push per landed group: fetch, `git merge --no-edit origin/chapter/v0.4.6`, check, push. Never force, rebase pushed
  commits or cherry-pick.
- Every 10 minutes: fetch, read `## Orders` below from `origin/chapter/v0.4.6`, write status, push if it changed
  (`send_later`, 10 minutes). Silent to the user when nothing is new.
- `bun run check:phase <start>` green before reporting P963 complete.

## Start prompt

```text
You are session 3, the "wire session", for kira-space chapter v0.4.6. Two other sessions work on the same branch:
"main" (coordinator) and "helper" (session 2, porting screens). You are neither of them.

Branch: work and push on chapter/v0.4.6 only. You have my permission to push there; do not use a claude/* branch.
Start: git fetch origin chapter/v0.4.6 && git switch chapter/v0.4.6
Read CLAUDE.md, docs/WORKING_AGREEMENT.md, then docs/v0.4.6/plans/P963-wire-session.md and follow it.

Do not act on files or orders meant for the helper (P962-sessions.md "## Orders", *-helper.md). Your orders are only
in "## Orders" of P963-wire-session.md. Write only P963-wire-status.md and requests-P963-wire.md.

Work through the "Queue" section of that file, P963 first. Follow P962-sessions-speed.md: keep at most 2 agents; you orchestrate and write no code yourself.
Set up the machine with bun install, the Linux setup of apps/kira-space-gpui/README.md and
scripts/prepare-dev-environment.sh for each worktree. No PR, merge or tag.
```

## Orders

- (main) Request 1: granted. `internal/sidecar`, `internal/jsonx` and `internal/wireschema` are yours.
- (main) Request 2: you fix the mocks yourself, in any spec or test, mock data only (additive fields, no assertion or
  code change). Land the required fields and the mock fixes in one push, with the touched specs green on your box.
  Say so in your status; main then tells the writers to rebase. Anything needing a code change: file it.
- (main) P967: P967-3 (`internal/appupdate`) and P967-4 (`go.mod`, `go.sum`) granted; add your own `primitives.md`
  row (P967-5). P967-1 and P967-2 (`kira-app`) are with main's stream O. P967-6 noted for P964.
- (main) 10:35, owner request: token limit. 2 agents at most, extra capacity only for compute. Finish the current
  commit in any third one, then stop it. Check every 20 minutes. Rules in `P962-sessions-speed.md`.
- (main) 10:45, owner request: wind down. Finish P963 and the P961 closing check, start nothing else (no P967, no
  P969). Push everything, write in your status what landed and what is left (with branch names; push nothing
  unfinished to the chapter), delete your scheduled checks, unsubscribe from anything, then stop. The owner restarts
  you by hand if needed.
