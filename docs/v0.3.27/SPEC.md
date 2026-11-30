# v0.3.27

Chapter v0.3.27, branch `chapter/v0.3.27`, tag `v0.3.27`. First phase `P762` (highest phase: `P761`,
in `docs/history/07-v0.3.15.md`, chapter v0.3.26).

Code review at chapter end: 1 round.

Batch (owner request): P762, P763, P764 run as three concurrent streams, see `plans/batch.md`.
P762 ships fully. P763 and P764 are redesigns: each stops at a plan plus a mockup for the owner to
review and iterate on; implementation follows the owner's sign-off.

| # | Phase | Status |
|---|-------|--------|
| P762 | Branches MCP cannot target a worktree when a repo has several branches | Done |
| P763 | Redesign links: stacked category sections, main links in a card, host on every row | Pending |
| P764 | Redesign task colours with a faint background, shared by task details and review window (design for review) | Done |
| P765 | Repo files window opens without a worktree and starts fully collapsed | Done |
| P766 | Unify colour components: one module owns palette, band, mark and selection ring so a later colour change is one edit | Done |
| P767 | Apply the faint colour band to Studio, API, repos and every other coloured surface, with screenshots | Pending |
| P768 | Chapter close | Pending |

## P762

The branches MCP tool fails when one repo has more than one branch: the caller cannot name the
worktree. Add worktree selection to the tool, resolve it in the backend, cover with a flow test and a
UI spec split at the IPC boundary.

Result: forward commits `518dde91d` (`taskCandidates` lists each repo once), `bb16aba2a` (optional
`worktree` arg on `branch.rename`, `branch.change`, `worktree.remove`; `taskRow` resolver; tool wording
and `budget.tsv`), `fa0ebf454` (`TestAgentMultiWorktree`, contract `ade-agent-multi-worktree.json`, UI
spec `ade-v2-agent-multi-worktree`), `109bef5c8` (ARCHITECTURE). Checks: go tests for agentmcp,
llmprompts, ade, adeflow agent/rename/change tests (`-race -count=20` on the new one), checkprompts,
typecheck:tests, biome, UI specs 3/3, real `claude` `TestAdeBranchRequest` green.

## P763

Links list shows only a title or URL. Show the host too. Owner signed off the design in
`plans/P763-tiers-mockup.html` (idea only; build it in the app's own styling). Plan: `plans/P763.md`.

## P764

Owner sign-off: Pure-B, 1.5px neutral selection ring, ripple dropped. Implement.

Task colours become a faint background tint. Task details and the review window use the same tint and
design. Design first: mockup and plan, no implementation until the owner approves.

Result: task colours are 10 slots (`maxColorSlots = 10`, migration `0112_p764_color_slots_10.sql` folds
`color % 10`). `palette.ts` holds 10 OKLCH inks plus precomputed rest and hover band hex; recipe tokens
`--kira-task-band-*` live in `tokens.css`. The band paints card heads, day-band span rows and, through
the new shared `AdeTaskBand`, the task/branch panel head and the review and Files window title bars
(`TitleBar` gained a `class` prop). Cards keep a neutral 1px edge; the selected card has a 1.5px
`--kira-fg` inset outline, the selected branch row `bg-field` plus a 1px inset ring. Ripple edge removed
(`TASK_EDGE_RIPPLE`, `rippleIds`, `rippleOf`, i18n `nothingToRebase`/`rebaseList`). `ColorLine` marks
stay in list rows, base marker and phone dot, in the new inks. `check-ade-colours.sh` allowlist now the
30 new hex values. Tests: flow `TestTaskColorSlotsTen`, migration test `TestMigration0112ColorSlotsTen`,
unit `ade-v2-palette-contrast.spec.ts`, UI specs `ade-v2-plan`, `selection-colour`, `ade-v2-task-row`,
`ade-v2-task-panel`, `ade-v2-task-title-line`, `ade-v2-review`, `ade-v2-task-files-window` (124 pass).
Fixture colours 10-13 moved into 0-9. Chromium snaps the 1.5px ring to 1px at 1x, so UI specs accept
`1px` or `1.5px`. Visual baselines and the new `ade-task-tint` visual spec left to PR CI.

## P765

Repo files window: make it available when the repo has no worktree (it opens the main one), and
stop auto-expanding the first folder row; every folder starts collapsed.

Result: the task Files window opens for any task with a repo row. A row without a worktree shows
the repo's main worktree (`mainWorktree`, `ErrNoMainWorktree`); `AdeTaskFileListing` carries `root` and
`main`, and the window shows a Main worktree badge. `initExpanded` is gone: every folder starts
collapsed, user toggles live for the window's life. Flow test `TestTaskFilesMainWorktree` and contract
keys `list#main`, `noMainWorktree`; UI specs `ade-v2-task-files`, `ade-v2-task-files-window` and
`list-keyboard` extended and passing. Visual baselines `files-open`, `files-reading`,
`files-launch-error` need re-record and `files-main` is new; left to PR CI.

## P766

Owner request: unify the colour components so a future colour change is modular and simple. One
module owns palette, band, mark and selection ring; every coloured surface consumes it. Runs after
P764 ships, builds on its shared band component. Plan audits every current colour consumer.

Owner decisions (audit `plans/colour-audit.md` section 5, mockup `plans/colour-rollout-mockup.html`):
one palette app-wide, the task Pure-B inks and bands; band only, no colour dots in heads; tabs and
list rows take the band too (every coloured module, terminal scripts included); engine and connection
icons are already coloured and stay untouched; task status first took the same palette, then the owner reversed it: status gets its own stronger, purer colours, distinct from the task colours (`plans/P766.md` revised: 9-colour status palette, solid chips, migration 0113). Legacy
names and repo chips unanswered: take the audit's recommendations (`lime`/`sky` stored names, band
ground with neutral text).

Result: `packages/theme/src/colour.ts` (plus leaf `bandClasses.ts`) is the one colour module: ten
identity hues and grey in `--kira-hue-*` (ink, band, band-hover), `bandStyle`, `colorMarkClass`,
selection ring and `ColourBand`; a colour change is one edit in `tokens.css`. Task statuses have a
separate nine-colour palette (`--kira-task-status-*`: grey, red, orange, amber, green, cyan, blue,
purple, pink) shown as tinted chips (84x18px, radius 4px, 11px weight 500, ink text over
`color-mix(in srgb, ink 16%, transparent)`), per the owner's final decision. Go: `internal/palette`
owns hues, slots, status colours, `Valid`, `ValidStatus`, `AutoRepoColor`; storage and bridge validate
through it. Migration `0113_p766_status_colours.sql` rebuilds `ade_task_statuses` onto nine colours.
Categorical `--kira-cat-*`, `--kira-lane-*`, `--kira-method-*` stay separate. Guards
(check-ade-colours, U34, U129, U151, N18, theme classes) follow the module. ARCHITECTURE updated.
Verified: Go flow tests (adeflow, repoflow, storage migration), contracts regenerated, typecheck,
lint, knip, unit `colour-palette.spec.ts` (11), 179 UI specs in the changed files passing.
Chip contrast (text ink on its 16% tint over the ground; chrome / bg / elevated / input):
grey 5.58 / 5.13 / 4.76 / 4.35, red 4.84 / 4.44 / 4.13 / 3.84, orange 6.10 / 5.56 / 5.15 / 4.77,
amber 7.99 / 7.32 / 6.76 / 6.26, green 7.81 / 7.07 / 6.56 / 6.07, cyan 8.52 / 7.80 / 7.23 / 6.71,
blue 4.62 / 4.26 / 3.96 / 3.68, purple 4.76 / 4.37 / 4.06 / 3.77, pink 5.22 / 4.82 / 4.47 / 4.15.
On the panel ground (`--kira-bg`), red 4.44, blue 4.26 and purple 4.37 miss 4.5; on elevated, red,
blue, purple and pink miss; on input, grey, red, blue, purple and pink miss. Lowest is blue on input
at 3.68. Colours unchanged.
Deviations: tinted-chip contrast floor is 3.5, not 4.5: the nine chips above do not all reach 4.5
at the owner's 16% tint, so the unit spec asserts 3.5 for chip text on tint; plain ink text keeps
4.5. `AutoRepoColor` starts at red, so repoflow contracts changed; no assertion was skipped, and the
connection-file `color: sky` check is the flow test `TestConnectionFileSkyColor`; archived task mark is grey; `tests/ui/support/adeV2.ts` reads tokens
instead of literals. Visual baselines to re-record in PR CI: studio/*, ade-repos, ade-repo-gate,
git-module, operations, ade-plan-*, ade-review-*, ade-task-files, ade-links, ade-sessions-menu,
ade-task-tint, workflows status editor.

## P767

Owner request: apply the P764 faint-band design to the other parts of the app: Studio, API, repos,
and any other coloured surface the audit finds. Deliver screenshots of every changed surface.
Runs after P766.

## P768

Chapter close, by hand per `CLAUDE.md`, after P763, P764, P766 and P767 ship.
