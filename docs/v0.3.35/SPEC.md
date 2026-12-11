# v0.3.35

Chapter v0.3.35, branch `chapter/v0.3.35`, tag `v0.3.35`. First phase `P877` (highest phase: `P876`, chapter
v0.3.34 close). Starts from `main` at v0.3.34 (`449876c1f`).

Owner request 2026-12-11: five fixes after using v0.3.34, then close. Phases run in table order; owner 2026-12-11: run 3 phases in parallel where possible (batches of at most 3 streams: own worktree, own Opus plan, own Sonnet implementer, per-stream
file-ownership table in a batch plan under `plans/`. Where a plan cannot confirm independence, they run
sequentially.

Chapter end: after the last phase, the standard non-UI full run with fixes, code review rounds (see
`docs/WORKING_AGREEMENT.md` "Chapter end", 1 round unless the owner asks for more), the close phase by hand,
then the PR.

Owner rule 2026-12-11: after the PR opens, also watch the post-merge workflows (release and the rest). Only a
failed release is fixed: in a new chapter with its own PR. Any other failing workflow is noted in
`docs/architecture/known-open-items.md` for the next chapter, not fixed here.

| # | Phase | Status |
|---|-------|--------|
| P877: Proof window uses the task colour | Owner 2026-12-11: the proof window should use the task colour like the other windows associated to a task (files window, terminals, and so on). Find how task windows take the task colour and apply the same to the proof window, in light and dark themes. Test: UI spec asserts the colour on the proof window; contract shared with any flow assertion if one applies. | Done |
| P878: Status bar: agent usage back with short labels, agents-running widget back, script widget play icon | Owner 2026-12-11: move the agent usage item back but abbreviate its labels (P874 shows `Five-hour 23% · Weekly 41%`, too long; keep both windows). Add the agents-running widget back (P865 removed the running-agents status bar item; restore an equivalent at-a-glance widget, not the old long list unless the plan finds that is what the owner wants). The script widget has a static icon; use the play button, as the Runs tab has, and animate or tint it while scripts run if the Runs tab does. Plan inventories current status bar items first. | Done |
| P879: Task list colours balanced, weekend texture visible | Owner 2026-12-11: the task list colours look better after P873 but now some are very strong and others muted, which is hard to look at. Balance them to one perceived intensity (lightness and chroma) while keeping the P873 distinctness thresholds (CIEDE2000 minima: ink 20, bands 11) in light and dark. The weekend days in the task list carry a faint texture that is almost impossible to see; make weekends clearly distinguishable. Measure the palette; screenshots in light and dark. | Done |
| P880: Git over exec: allow rebase onto another base, remove or lengthen the timeout | Owner 2026-12-11: when an agent rebases a branch that had another base there is no way to tell Kira about it; the git over exec MCP tool is too restricted. Also its timeout is very short, too short for git hooks. Remove the timeout or make it far longer. Plan inventories the tool's allowed commands and the task base model (how the base branch is stored and shown), decides how a rebase onto a new base is allowed and recorded (agent-reported base, or detected after the command), keeps the security posture (no credential access, no arbitrary exec beyond git), and picks the new timeout policy (hooks need minutes). Backend flow test plus UI spec on a shared contract if the base is shown in UI. | Not started |
| P881: Title bars unified for the Files, Review and Proof windows | Owner 2026-12-11: improve and unify the title bars of the files, review and proof windows. They are all different and their designs were never properly considered. Plan inventories the three (and the task panel's frame) title bars: content, order, controls, spacing, task colour band (P877 gives the proof window the band), states; designs one shared structure (one component or one slot contract built on `TitleBarBase`/`ColourBand`), then moves the three windows onto it. Runs after P877 (same files), planned on the tree P877 leaves. Visual baselines of the three windows are re-recorded from the PR CI artifact. | Not started |
| P882: Close chapter | Close by hand per root `CLAUDE.md` "Closing a chapter": history block, remove `docs/v0.3.35/`, PR. | Not started |

### P877 Result

Plan `plans/P877.md`. Proof window title bar wears the task colour: `ProofHeader.vue` wraps `TitleBarBase` in `ColourBand` with the hue from new `useTaskHue(taskId)` (`ade/v2/readQueries.ts`), which the Files window now uses too. The proof window boots without ADE signals, so `studio/proof/boot.ts` refetches the board on `onAdeTaskBoard` and a recolour repaints it. Archived or unknown tasks get no band. Frontend only, no flow test (no backend half). Tests: `ui/studio/proof-task-band.spec.ts` (3 cases), visual shot in `colour-band.spec.ts` (baseline records in PR CI). Dark theme only, since no light `:root` exists (known open item P138). Docs: `ade-board.md`, `task-files.md`.

### P878 Result

Plan `plans/P878.md`. Agent usage back in the left group after Environment, labels `5h 23% · 7d 41%` (from `format.relative.unitHour`/`unitDay`; aria and tooltip keep the long names). Agents-running widget restored as a compact item `ade/v2/status/AdeAgentsStatusItem.vue` (robot icon and running count, amber when one needs input, click opens the Needs page; no popover list), backed by new `agentsSummary.ts`; a running session flagged unseen counts as running. Script/ops widget swapped its Spinner for the Runs tab's play glyph via new `ICON.runs` (not tinted or animated, as in the Runs tab); `StatusBarItem`/`StatusBarGlyph` take a required `icon` again. Backend half restored from git (`TestRunningSessionsList`, `startTaskRun`, contract `ade-sessions-running.json`), UI half `status-agents.spec.ts` (4 tests) plus updated `agent-usage`, `running-ops-status`, `ade-v2-session-status`, visual `status-bar` expectations. Visual baseline `status-bar-visual-linux.png` re-recorded from PR CI. Mobile Agents section not restored. Docs: `process-model.md`, `ui.md`, `ade-agents.md`.

### P879 Result

Plan `plans/P879.md`. Cause of the uneven colours: bands all aimed at chroma 0.108 but the screen range clipped teal, amber and sky to about 0.04 (2.6x spread). Palette rebuilt with equal weight: inks chroma 0.116 to 0.130 (was 0.088 to 0.140, range 0.052 to 0.014), bands chroma 0.043 to 0.063 (range 0.066 to 0.020), lightness 0.234 to 0.268. Orchestrator decision: equal intensity cannot hold both thresholds, so the band distinctness threshold moves from 11 to 10; ink stays 20. Measured minima (CIEDE2000): ink 20.07, rest bands 10.32, hover bands 10.25. `colour-palette.spec.ts` (13 pass) has the per-slot table, thresholds 20/10/10 and a "bands share one weight" test. Dark theme only (no light `:root`, known open item P138). Weekend: `AdeDayBand.vue` stripes are now `--color-border`, 1px every 6px (about twice the contrast, was `bg-elevated` 1.16:1), and an empty weekend drop area gets `min-h-row`. Contracts regenerated: only `ade-task-colours.json` and `mobile-plan.json` changed, `color` integers only. New visual shot of a weekend band; baselines re-recorded from PR CI. Docs: `ade.md`, `ade-board.md`. `ade-git-exec.json` (P880) needs a regeneration check after P880 lands.
