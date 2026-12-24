# P962 with two sessions

Main session coordinates. Helper session does only what this file delegates to it and follows the main session's
updates. Only the main session edits this file.

## Files

| File | Writer | Holds |
|---|---|---|
| `P962-sessions.md` (this) | main | split, rules, `## Orders` |
| `P962-sessions-helper.md` | helper | status per stream, landed tips, blockers, questions |
| `requests-P962-helper.md` | helper | frozen-crate and harness requests |

One writer per file, so these never conflict.

## Split

| Session | Workers (max 4 each) | Streams |
|---|---|---|
| Main | owner, 3 lanes | O (step 0b, seams, harness, frozen crates), A, D, B, G |
| Helper | 3 lanes, 1 Opus reviewer | C, F, E |

- Helper lanes: C, F, E, each its own writer. E touches `kira-ade-task` as G does: main starts G only after E lands,
  or says otherwise in `## Orders`.
- Helper reviews its own packets (`review-P962-{c,e,f}.md`). Main reviews the rest.
- Cross-session needs: F4's environment field needs D2 (main). C5 and E3 need `kira-markdown` (main, step 0b).
  Until then helper builds the rest of the slice and says so in its status file.
- Helper may start now: the plan's early work for C and F. Views and seams start when `## Orders` says `0b landed`.

## Git

- Both sessions work and push on `chapter/v0.4.6` only. Never a `claude/*` branch: `.githooks/pre-push` refuses it.
- Push per landed slice: `git fetch origin chapter/v0.4.6`, `git merge --no-edit origin/chapter/v0.4.6`, check, push.
  Never force, never rebase pushed commits, never cherry-pick.
- Conflicts: `gpui-pending.json` with `bun scripts/checks/gpuiPending.ts --resolve`; spec lock is one file per stream.
- Helper edits no frozen crate, manifest or `tests/support`. It files a request and keeps going. A change that
  cannot wait is named in its status file; main answers in `## Orders`.

## Every 10 minutes (both sessions)

`git fetch origin chapter/v0.4.6`, read the other session's files from `origin/chapter/v0.4.6` (`git show`), act on
what is new, merge if behind and the tree is clean. Schedule the next check with `send_later` (10 minutes,
`initiation: human_request`). Say nothing to the user when nothing changed. Stop checking when the helper's streams
are done or `## Orders` says `stop`.

## Helper setup

Fresh container. `bun install`, the Linux setup of `apps/kira-space-gpui/README.md` plus `xdotool`, three persistent
worktrees `../wt-1` to `../wt-3`, each prepared with `scripts/prepare-dev-environment.sh` (`docs/DEV_ENVIRONMENT.md`).
Read `CLAUDE.md`, `WORKING_AGREEMENT.md`, `P962.md`, this file.

## Helper start prompt

> You are the helper session for phase P962 of kira-space, branch `chapter/v0.4.6`. Another session coordinates.
> Read `docs/v0.4.6/plans/P962-sessions.md` and follow it: do only the work it delegates to you, run up to 4 workers,
> check git every 10 minutes, push to `chapter/v0.4.6` only. No PR, merge or tag.

## Orders

- (main) Start with early work of C and F. 0b not landed.
