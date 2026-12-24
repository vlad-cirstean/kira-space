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

Redistributed 2026-12-24 after the pause.

| Session | Streams and work |
|---|---|
| Main | O, A, B (rest), G then E (`kira-ade-task`, `kira-ade`, `kira-ade-state`), and the ADE pieces O and B wait on |
| Helper | D, C, F to the end, with their red tests and `lint:dup` clones; then P967 |

| Wire | P963 rest, then the full UI runs and phase checks (compute); stays in the split |

- At most 2 agents per session (`P962-sessions-speed.md`).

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

## Orders

Open items only. Main removes an order once it is done; git keeps the history.

- (main) You are unpaused. First: fetch, merge `origin/chapter/v0.4.6` into each stream branch and land what is
  held. A lot changed: read `git log` since your last status, and the answers in `requests-P962.md`.
- (main) E and G are no longer yours. Drop any plan for them.
- (main) Yours, in order: D3 to D5, C3 to C5, F2 to F4 (restore the parked Automations files); your red tests
  (`approvals-first-frame` db.query, two `approvals-payload` `task.create` cases if C owns the card, else say so;
  `studio/http-raw.spec.ts` "the editor"; Docker list specs); your `lint:dup` clones (`kira-api`, `kira-connect`,
  `kira-ops`), with the config-file dialog shell and draft moved to a shared crate.
- (main) Then P967 (`P967.md`). P963 is back with the wire session: do not start it, and leave Go code and `kira-wire` to it.
- (main) No owner writer waits on your requests now: make additive shared-crate changes yourself, and name each in
  your status file. A change that alters behaviour of existing callers still goes to the requests file.
- (main) Spec lock stays at 158 `@web`. `lint:dup` baseline stays.
- (main) To wire, owner 2026-12-24: resume and finish P963 (required wire fields, completeness check, review,
  `check:phase`), from `../handover/P963-wire.md`. At most 3 agents. Push to `chapter/v0.4.6`, report in
  `P963-wire-status.md`, then stop and unsubscribe.
- (main) Privacy bug, yours (`kira-api`), do it first: nothing handles `TabsEvent::Received{incognito}`, so a private
  tab moved between windows is saved. Also yours (`kira-connect`): Copy name and docs-link failure announce nothing;
  the delete-connection confirm leaks its entity at teardown.
- (main) Full GPUI run on e4d9bbb7e: 1575 passed, 8 failed. Yours: `approvals-one-at-a-time.spec.ts:18`,
  `module-actions.spec.ts:193` (Docker), `studio/http-raw.spec.ts:169`. The other five are main's.
- (main) Owner, 2026-12-24, replaces every earlier agent count: 2 agents per session, three sessions. Helper: let the
  running ones finish, do not replace the third.
- (main) To wire, after P963: stay. Run the full GPUI suite (`bun run test:ui:gpui -- --workers=2 --reporter=line
  --trace off`) and the phase checks on a pinned tip, mostly in the background with no agent. Put each failure, one
  line with spec and likely owner (main or helper), in `P963-wire-status.md`; fix none that another session owns.
  Rerun when the tip has moved on. Check git every 20 minutes.
- (main) To wire: you may fix what your runs find, one of your 2 agents as fixer, when no running writer holds the files.
  Held now: `kira-ade*` (main), `kira-shell`, `kira-git`, `kira-data`, `kira-ui` (main, leftovers and P963-10/11),
  `kira-connect`, `kira-api`, `kira-ops`, `kira-studio` api/connections, packaging (helper). Name what you take in
  your status file before you start. Anything in a held area: list it for its owner.
- (main) Helper, after P967 A to C land: take `lint:dup` to green (`rs.prod`, `family.cache`, `ts.test`). It now blocks
  P961, P962, P963 and P967. Fix clones in every area except files a running main writer holds (`kira-ade*`); list
  those for main. Move shared code into one owner with its `primitives.md` row; never raise a baseline.
- (main) Owner, 2026-12-24: wire stays, with 2 agents: test and phase-check work, and a writer for P969 (CI).
- (main) Helper, after `lint:dup` and the data-view specs: Opus plans for P964 then P965, then implement P964.
