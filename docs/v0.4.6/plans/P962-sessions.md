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

Give the helper as much as possible; work and machine time both. Main keeps only what must happen in one place.

| Session | Workers (max 4 each) | Streams | Web lines |
|---|---|---|---|
| Main | owner, lanes A and B, reviewer | O, A, B | about 47k less G |
| Helper | 3 lanes (D, C, F, then E, G), reviewer | D, C, F, E, G | about 61k plus G |

- This replaces P962.md's lane order. E touches `kira-ade-task` as G does: main starts G only after E lands,
  or says otherwise in `## Orders`.
- Helper reviews its own packets, and main's when its reviewer is free and `## Orders` names them.
- Cross-session needs: C5 and E3 need `kira-markdown` (main, step 0b). Until then helper builds the rest of the slice
  and says so in its status file. D2 to F4 stays inside the helper.
- Helper starts when step 0b has landed and is pushed.

## Machine time

- Each session compiles and tests its own streams on its own box; neither runs the other's specs while building.
- H3 spec run is split at one pinned commit: helper runs the specs of D, C, F, E and fixes their failures; main runs
  the rest. Cross-cutting specs, look compare, speed and real-app checks stay with main unless ordered over.
- Fixers work in the session whose stream failed.

## Later phases

Every plan from P964 on names what each session takes, on the same rule. While main waits or runs a batch, the helper
gets the next item: review, fixes, its spec share, or the next phase's plan.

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
`initiation: human_request`). Say nothing to the user when nothing changed. Stop checking when `## Orders` says `stop`;
main says it only when nothing is left to delegate.

## Helper setup

Fresh container. `bun install`, the Linux setup of `apps/kira-space-gpui/README.md` plus `xdotool`, three persistent
worktrees `../wt-1` to `../wt-3`, each prepared with `scripts/prepare-dev-environment.sh` (`docs/DEV_ENVIRONMENT.md`).
Read `CLAUDE.md`, `WORKING_AGREEMENT.md`, `P962.md`, this file.

## Helper start prompt

Paste into a new session on this repository, after this file is pushed.

```text
You are the helper session for phase P962 of kira-space (moving the desktop UI from Vue to GPUI). Another session is the
main one: it coordinates, you do only what it delegates to you.

Branch: work and push on chapter/v0.4.6 only. You have my permission to push there; do not use a claude/* branch.
Start: git fetch origin chapter/v0.4.6 && git switch chapter/v0.4.6
Then read, in order: CLAUDE.md, docs/WORKING_AGREEMENT.md, docs/v0.4.6/plans/P962-sessions.md (split, git rules,
your orders), docs/v0.4.6/plans/P962.md (your streams: D, C, F, then E).
Set up the machine as "Helper setup" in P962-sessions.md says.
Begin with whatever "## Orders" in that file says. Before step 0b is marked landed, do only the plan's early work
for D, C and F that is not already on the branch.

Run up to 4 workers: 3 writers and 1 reviewer. You orchestrate and write no code yourself.
Every 10 minutes, fetch and read the main session's orders (use send_later). Report in P962-sessions-helper.md and
ask for shared changes in requests-P962-helper.md. No PR, merge or tag.
```

## Orders` |
| `P962-sessions-helper.md` | helper | status per stream, landed tips, blockers, questions |
| `requests-P962-helper.md` | helper | frozen-crate and harness requests |

One writer per file, so these never conflict.

## Split

Give the helper as much as possible; work and machine time both. Main keeps only what must happen in one place.

| Session | Workers (max 4 each) | Streams | Web lines |
|---|---|---|---|
| Main | owner, lanes A and B, reviewer | O, A, B | about 47k less G |
| Helper | 3 lanes (D, C, F, then E, G), reviewer | D, C, F, E, G | about 61k plus G |

- This replaces P962.md's lane order. E touches `kira-ade-task` as G does: main starts G only after E lands,
  or says otherwise in `## Orders`.
- Helper reviews its own packets, and main's when its reviewer is free and `## Orders` names them.
- Cross-session needs: C5 and E3 need `kira-markdown` (main, step 0b). Until then helper builds the rest of the slice
  and says so in its status file. D2 to F4 stays inside the helper.
- Helper starts when step 0b has landed and is pushed.

## Machine time

- Each session compiles and tests its own streams on its own box; neither runs the other's specs while building.
- H3 spec run is split at one pinned commit: helper runs the specs of D, C, F, E and fixes their failures; main runs
  the rest. Cross-cutting specs, look compare, speed and real-app checks stay with main unless ordered over.
- Fixers work in the session whose stream failed.

## Later phases

Every plan from P964 on names what each session takes, on the same rule. While main waits or runs a batch, the helper
gets the next item: review, fixes, its spec share, or the next phase's plan.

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
`initiation: human_request`). Say nothing to the user when nothing changed. Stop checking when `## Orders` says `stop`;
main says it only when nothing is left to delegate.

## Helper setup

Fresh container. `bun install`, the Linux setup of `apps/kira-space-gpui/README.md` plus `xdotool`, three persistent
worktrees `../wt-1` to `../wt-3`, each prepared with `scripts/prepare-dev-environment.sh` (`docs/DEV_ENVIRONMENT.md`).
Read `CLAUDE.md`, `WORKING_AGREEMENT.md`, `P962.md`, this file.

## Helper start prompt

> You are the helper session for phase P962 of kira-space, branch `chapter/v0.4.6`. Another session coordinates.
> Read `docs/v0.4.6/plans/P962-sessions.md` and follow it: do only the work it delegates to you, run up to 4 workers,
> check git every 10 minutes, push to `chapter/v0.4.6` only. No PR, merge or tag.

## Orders

- (main) 0b landed at b71d4fe55 (item 6 partial, see "Step 0b, left open" in requests-P962.md). Start D, C, F now.
- (main) Packet O1 (step 0b) is under review: build on it, merge lane work only once this file says "O1 reviewed".
- (main) 09:05: your requests (F restore rows, run_trigger_words, F-1, F-2, base64, primitives rows, Secret::expose, reorder edge) are with the owner fixer; answered in requests-P962.md when landed. Carry on with other slices meanwhile.
- (main) O1 reviewed at 218515fce. Merge lane work. Signatures changed in `kira_ui` `FieldTable`, `SuggestField`: see "Seams changed by O1" in requests-P962.md.
- (main) 09:40: your requests are answered in requests-P962.md (restore, runs, query matcher, Secret::expose, move_block_beside, primitives rows). `base64` comes with lane A; D3 may add the same line with its first use.
- (main) 09:55: D1 requests are with the owner (stream O), URGENT first: shared tree panel and InlineEdit keys. Do not extract it yourselves; keep D1 held and go on with D2 and other slices.
- (main) 10:05, to the HELPER (session 2): a third session, "wire", now works on this branch (P963, then CI). Its files are `P963-wire-session.md`, `P963-wire-status.md`, `requests-P963-wire.md`: not yours, do not read them as orders or answer them. Your files and orders are unchanged. Do not edit `apps/kira-space/**` or `crates/kira-wire`; ask in your requests file.
- (main) 10:20, spec ports: the 10:05 limit covers Go code only (`apps/kira-space/internal`, `cmd`, root `*.go`, `crates/kira-wire`). Spec ports under `apps/kira-space/tests/ui` and `data-*` attributes in `packages/*` are yours as before. F1 may land.
- (main) 10:20, more work: G (`kira-ade-task`) is now yours, after E. Keep 3 writers and 1 reviewer busy at all times: if a lane is held on a request, start the next slice or lane. When your reviewer is free, review main's landed stream O slices and write `review-P962-o-helper.md`; main fixes. C1 requests are with main's owner and lane A writers.
- (main) 10:25, to the helper: follow `P962-sessions-speed.md`; keep all 3 writer streams and the reviewer busy.
- (main) 10:07, to the helper: spec lock stays at 158 `@web`: fold the two new F1 tests into existing `@web` tests, do not raise the lock. The `lint:dup` red tip and the F1 owner requests are with main's stream O writer.
