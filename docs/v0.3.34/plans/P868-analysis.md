# P868 analysis (Stream C, analyst)

Input: `P868-measurements.md` (base `87ad030e`). Threshold (P868.md): above 16 ms on an interaction,
above 100 ms on a user wait, above 10 MB retained and growing, above 10% of startup, or a §1 budget
broken. Below: no lever.

Method: Chromium CDP `Profiler` (100 µs sampling, about 1.7x inflation against unprofiled wall) on a
sourcemap build of the test bundle; self time and inclusive time per innermost first-party frame;
Go `-cpuprofile` plus `go tool pprof -top`; codegraph for call paths. Probe specs were scratch
(`tests/perf/heap-zz-analyst-*.spec.ts`), deleted before commit. Every run under the machine lock;
`load1` at lock time per item. Line numbers are at base `87ad030e`.

## Items

### A1 Review `FileTree` filter at 50,000 files

Verdict: lever. 902 ms for 6 keystrokes (`load1` 0.00), about 150 ms per keystroke at 50k, 38 ms at 5k
(226 ms / 6); both above one frame on an interaction.
Cause: each keystroke builds the filtered tree twice and derives two more full passes:
- `FileTree.vue:122` `indexed` (filterFiles) and `:126` `tree` (buildFileTree, sort by `compareNatural`).
- `ReviewView.vue:359-365` `orderedPaths` calls `orderedFilePaths` (`lib/fileTreeModel.ts:195-206`):
  a second `filterFiles` + `buildFileTree` + full `flattenTreeRows`, over a fresh
  `files.value.map(entry => entry.change)` array, so nothing is shared.
- `FileTree.vue:388` `folderReview` (`lib/folderReview.ts:14-47`, `paths.push(...part.paths)` per
  level, O(n·depth)) and `useReviewStepping.ts:30-47` `slots` (Map of 50k plus `reviewAttention` per
  path) rerun on each new tree.
- No debounce: `FileTree.vue:94-97` `onFilterInput` / the panel toolbar v-model write `filter` per
  key.
Profile at 50k (883 ms busy): `lib/fileTreeModel.ts` 364 ms inclusive (`orderedFilePaths` 154 self,
tree computed 136, `filterFiles` 38, `flattenTreeRows` 22, `finalize` 15), `FileTree.vue` 153,
`match.ts` 61 (`compareNatural` 43, `matchesQuery` 18), `folderReview.ts` 57, `useReviewStepping.ts`
39, GC 82.
Fix:
1. Debounce the filter with VueUse `refDebounced` (about 120 ms) where `ReviewView.vue` owns the
   `filter` ref, feeding `FileTree` `:filter` and `orderedPaths` from the debounced ref; the input
   keeps the live value.
2. Build the filtered tree once: a single-entry memo in `lib/fileTreeModel.ts`
   (`filteredTree(files, filter)` keyed on files array identity plus filter) used by
   `FileTree.vue:122-126` and `orderedFilePaths`; `ReviewView.vue:361` passes the stable
   `reviewFiles.value?.changes.value` (the array `ReviewFilesPane.vue:78` hands `FileTree`) instead of
   a fresh `.map`.
3. `folderReview.ts:14-47`: collect paths into one array per call (pass an accumulator down) instead
   of spreading child arrays at each level.
Expected: per keystroke at 50k about 150 ms to 70-80 ms; a 6-key burst 902 ms to about 200 ms (one
build after the debounce). 5k per keystroke 38 ms to under 16 ms.
Risk: debounce delays the list by the debounce window; the filter input itself stays live. Memo keyed
on identity: a mutated-in-place files array would serve stale rows (`reviewFiles.ts:58` `changes` is
a `shallowRef` replaced per result at `:135`, so identity tracks content).
Files to touch: `packages/git-ui/src/components/review/ReviewView.vue`,
`packages/git-ui/src/components/FileTree.vue`, `packages/git-ui/src/lib/fileTreeModel.ts`,
`packages/git-ui/src/lib/folderReview.ts`.
Owner: Stream C (`packages/git-ui/src/**`). No handover.

### A2 Review `FileTree` scroll at 50,000 files

Verdict: no lever. Rerun at `load1` 0.00: flick p50 17 ms, p95 17 ms, 0 frames over 50 ms at both 5k
and 50k, filtered and unfiltered (recorded 34-36 ms p50 was taken under contention). Profile of the
50k flick: 5.4 s idle of 7.1 s, no first-party hot frame.

### A3 ADE file tree expand

Verdict: lever at 50k only. Expand 310 ms at 50k, 113 ms at 5k (`load1` 0.95; recorded 321 / 171).
At 5k the N-dependent part is about 14 ms (`fileTreeModel.ts` inclusive); the rest is the fixed
fetch-and-mount path (52 ms of Vue patch with no first-party frame), so 5k is no lever for this fix.
At 50k: `fileTreeModel.ts` 121 ms inclusive (`dirRows` 59 self, `compareNatural` 19, `byKind` 8),
Vue reactivity get/track 45-56 ms, GC 28.
Cause: `AdeFileTree.vue:81-90` `rows` recomputes on every expand and calls `dirRows`
(`ade/v2/files/fileTreeModel.ts:27-51`), which copies and re-sorts every loaded listing
(`[...(listings[dir] ?? [])].sort(byKind)`, line 35) per recompute, not only the new one. The
listings come from `useQueries` data (`AdeFileTree.vue:69-74`), deep-reactive, so every entry read
goes through a proxy `get`/`track`.
Fix:
1. `fileTreeModel.ts:35`: sort each listing once, cached in a `WeakMap` keyed on the raw entries
   array (`toRaw`), reused until the query returns a new array.
2. `AdeFileTree.vue:72-74`: hand `dirRows` raw arrays (`toRaw(d.data.entries)`), so the walk does not
   track 50k proxy reads; the `useQueries` result still drives recompute.
Expected: 50k expand 310 ms to about 150 ms (sort 27 ms and reactivity 45-56 ms gone, `dirRows` walk
remains). 5k unchanged inside noise.
Risk: low; cache lifetime follows the query data array. Sort order unchanged.
Files to touch: `apps/kira-space/frontend/src/ade/v2/files/fileTreeModel.ts` (Stream B),
`apps/kira-space/frontend/src/ade/v2/files/AdeFileTree.vue` (Stream C).
Owner: C for `AdeFileTree.vue`; `fileTreeModel.ts` is B-owned: grant request at the gate (C lists it,
B's list does not name it), else handover of fix 1 to B.

### A4 Git graph first rows (4.8-5.1 s)

Verdict: no lever in the app; probe defect. Profile (`load1` 0.81): 5.3 s of 5.7 s in
`packages/git-core/src/store/shaTable.ts` (`shaEqualsRow` 4.0 s, `#findSlot` 1.2 s).
Cause: the probe's fake shas, `graph-scroll.spec.ts:28` `(i + 1).toString(16).padStart(40, '0')`,
share 4 leading zero bytes. `ShaTable` hashes the first 4 bytes (`shaTable.ts:43-49`, documented as
safe because git ids are uniform), so every sha lands in slot 0 and linear probing
(`shaTable.ts:221-231`) goes O(n²): about 50M row compares for 10,000 commits. Real git ids are
uniform; Go `graph.stream` first chunk is 180 ms (P868-05). Same probe with one chunk held
(`hold=1`, 500 rows): first rows 344 ms.
Fix: probe only. `tests/perf/graph-scroll.spec.ts:28`: generate uniform shas (for example hex of a
SHA-1 of `i`, or a 32-bit mix of `i` in the leading 4 bytes), then re-measure first rows. No app
change: real ids do not collide; mixing the hash would only protect against synthetic ids.
Expected: first rows about 5 s to about 0.35-0.5 s in the probe (the measured number becomes the app's).
Risk: none to the app. `docs/PERF.md` records no graph-scroll first-rows number, so no history moves.
Files to touch: `apps/kira-space/tests/perf/graph-scroll.spec.ts`.
Owner: Stream C (`tests/perf/**`).

### A5 fswatch new-tree (2.3 s wall)

Verdict: no lever. Rerun x3 (`load1` 0.91-0.78) with `-cpuprofile`: new-tree write wall 1584 / 1291 /
2482 ms, existing-dirs 223 / 1816 / 472 ms; spread is the test's own writes, both scenarios.
pprof: `os.WriteFile` 72-75% and `Syscall6` 82-87% flat are the test writing 10,000 files;
watcher code (`fsnotifyBackend.run`, `Watcher.handle`, `scope.admit`, `sink.offer`) totals 0.17 s
cumulative across both scenarios, 20,000 files (about 8 µs per file, off the UI thread).
`settledMs - writeMs` is 55 ms in every run.
Cause: the "write wall" metric in `internal/fswatch/watch_perf_test.go` is the test's file creation,
and its CPU is whole-process rusage including those writes.
Fix: none in the app. Optional probe change (C-owned): report watcher latency as settled minus last
write and watcher CPU from the profile, so the number stops reading as watcher cost.

### A6 Review window duplicate bound calls

Verdict: no lever by threshold; cause in the app, not the mock. The duplicates run concurrently and
cost 11.6 ms (`fileDiff` huge range), 1.7 ms (sinceReview), 4.9 ms (`comment.list`) in Go each.
Cause:
- `review.fileDiff` x2 per file open: `packages/git-ui/src/state/reviewFiles.ts:159-164`
  `selectFile` runs `#loadDiff()` (217-242) for metadata only (status text and error in
  `ReviewFilesPane.vue:135-149`, `:224`) and `#openInEditor`, whose editor
  (`apps/kira-space/frontend/src/views/repo/reviewSource.ts:185-197`) sends the same `fileDiff`.
- `file.read` x2 per switch: same pair of paths.
- `review.comment.list` x2 on open: `ade/v2/review/useReviewComments.ts` (TanStack key
  `['reviewComments', gitRepoId, branch]`) and `packages/git-ui/src/state/reviewComments.ts`
  `ReviewCommentsState.#load` (created in `ReviewView.vue:132`); `reviewSource.ts:198-205`
  `loadComments` fetches again per file switch.
The mock (`gitStreamMock.ts`) records each request once.
Fix (optional, recorded for a later phase, not in the P868 fix list): share the editor's diff result
with `ReviewFilesState` (one request, two readers), and read comments from one owner.

### A7 ADE board push re-renders

Verdict: lever. One push at 200 tasks (`load1` 0.89): main-thread work about 27 ms profiled per push
(408 ms busy over 15 pushes), emit to settled 59.1 ms median [56.6-65.7], 392 component updates for 8 DOM
mutations; above one frame while the board scrolls.
Trigger probe (dev bundle, `onRenderTriggered` per instance, per push): `AdeStepBlock` 41.0 no prop or
dep change plus 5.7 `props:card`; `AdeRow` 15.8 no change plus 12.2 `card` deep read; `AdeBranchRow`
14.0 dep trigger (computed); `AdeTaskCard` 6.7 dep trigger plus 1.3 `props:card`. So 8 of 10 cards
re-render per push while only one card's model changed identity; the rest are forced child updates.
Profile per push: Vue patch with no first-party frame about 11 ms, i18n `t()` 3.5 ms, `usePlanModel.ts`
2.9, `weekdayNames` 1.2 (`theme/format.ts:218`, a fresh `Intl.DateTimeFormat` plus 7 formats per
`dayLabel` call, per card).
Cause:
1. Card computeds return fresh values on every push although their inputs for that card did not
   change: `AdeTaskCard.vue:71` `choices` (`useReviewCode.choicesOf` reads `view.value.graph`),
   `:92-96` `baseChoices` (`changeBaseChoices` over the whole `view` and `boardQuery.data`), `:68`
   `taskUpdates` (`?? []` makes a new empty array per recompute). Each new array triggers the card's
   render effect. `AdeBranchRow.vue:81` `choice` (`reviewCode.choiceOf`) is the same pattern for rows.
2. Forced child updates: a slot whose content reads a `v-for` variable compiles as dynamic slots, so
   every parent render re-renders each child. `panel/AdeWorkflowBlock.vue:82`
   (`<AdeStepBlock v-for="b in card.blocks">` with slot content) and the run-line `AdeRow` loop in
   `panel/AdeStepBlock.vue` (slot content reads `rl`). These fire for the open task panel on each
   rebuild of its card.
3. `board/calendar.ts:133-138` `dayLabel` calls `weekdayNames()` per call.
Fix:
1. `AdeTaskCard.vue:68,71,92-96` and `AdeBranchRow.vue:81`: keep the previous value when equal, with
   Vue 3.5 `computed((prev) => (prev === undefined ? next() : replaceEqualDeep(prev, next())))`
   (`replaceEqualDeep` from `@tanstack/vue-query`, already used by `planModelMemo.ts`); a module
   constant `EMPTY` for the `?? []` case.
2. `board/calendar.ts`: cache `weekdayNames()` / `monthNames('short')` once per module (locale is
   fixed for the session).
3. Handover to B (panel/ files): pass the `AdeStepBlock` action slot content as props or a single
   stable scoped slot so `AdeWorkflowBlock.vue:82` and the `AdeStepBlock` run-line loop stop forcing
   child renders.
Expected: fixes 1-2: card re-renders per push 8 to 1-2, component updates per push 392 to about 200,
main-thread per push 27 to about 17 ms profiled (about 16 to 10 ms unprofiled), emit to settled 59 to
about 50 ms. Fix 3 (B) takes the panel share (`AdeStepBlock` 47 plus `AdeRow` 28 and their children),
about another 100-150 updates.
Risk: an equality keep that hides a real change would show a stale menu or tip: `replaceEqualDeep`
compares structure, so only plain-data values are kept; anything non-plain falls back to the new value.
Files to touch: `apps/kira-space/frontend/src/ade/v2/plan/AdeTaskCard.vue`,
`apps/kira-space/frontend/src/ade/v2/plan/AdeBranchRow.vue`,
`apps/kira-space/frontend/src/ade/v2/board/calendar.ts` (all C). Handover:
`apps/kira-space/frontend/src/ade/v2/panel/AdeWorkflowBlock.vue`,
`apps/kira-space/frontend/src/ade/v2/panel/AdeStepBlock.vue` (B).
Owner: C for fixes 1-2; B for fix 3 (handover, not listed by C).

### A8 Startup: entry chunk and pre-card long tasks

Verdict: lever. First card 565-595 ms; long tasks before it about 290 ms (about 50% of startup).
Profile (5 reloads, `load1` 0.95, profiled about 1.7x): module top-level eval only 14-19 ms; 0-300 ms
mostly idle (about 145 ms) waiting for off-thread load and compile of the 4.35 MB entry; 300-1000 ms
mount and render (runtime-core about 170 ms, reactivity 90, reka-ui 55, GC 32-52).
Two causes, each with a fix:
1. Entry chunk carries code the ADE first card never runs. Sourcemap byte split of
   `index-*.js` (4.46 MB): `frontend/src/studio` 824 KB, `slickgrid` 232 KB, `packages/docker-ui`
   97 KB, about 1.15 MB (26%). Pulled in eagerly by `workbench/tabViews.ts:1-19` (every tab view,
   Studio Browse/Console/Definition/Document/Data(grid)/Grpc/Http/KeyValue/Stream and repo
   Graph/File/Diff/MultiDiff/LocalFile, `TAB_VIEWS` at `:23`), `workbench/modes.ts:5-12` (GitNewTab,
   GitPanel, GitStart, ApiStart, CollectionsPanel, ProjectPanel, StudioStart; Automations, ApiNewTab and
   Docker are already async at `:42-44`, `:61`, `:69-70`), and `App.vue` secondary windows and dialogs
   (`:35` AdeTaskFilesWindow, `:37` AdeReviewWindow, `:44` CaptureWindow, `:46` ConfigSyncReviewWindow,
   `:49` OpenedFilesWindow, `:61` ApiDialogs, `:66-69` Studio connection dialogs, `:70` ProofWindow,
   `:75` UploadObjectDialog, `:78` GitCredentialDialog, `:80` MobilePairingDialog, `:82` SettingsDialog).
   Fix: `defineAsyncComponent` for those entries (TAB_VIEWS values, the listed modes, App.vue windows
   and dialogs, rendered only under their open flag), plus an idle prefetch after the first card for
   the review and files windows so their first open stays instant.
   Expected: entry about 4.46 to about 3.3 MB; first card about 40-55 ms earlier (proportional share
   of the 145 ms pre-DCL wait plus less lazy compile on the main thread).
2. Overlay wrappers mount eagerly. Component instances before the first card (dev bundle, devtools
   hook): 3,971, of which tooltip trees 139 x about 8 instances (TooltipRoot, Tooltip.vue,
   TooltipTrigger x2, TooltipPortal, TooltipContent x2, PopperRoot/Anchor, Presence, Teleport), 36
   DropdownMenu trees and 37 Popover trees: about 1,700 instances (44%) that render nothing until
   opened. Setup time attributed to overlay component files: 64.5 / 67.1 / 64.6 ms profiled in 3
   reloads, plus their share of the 483 ms patch time with no component frame.
   Fix: `packages/theme/src/components/TextTooltip.vue` and `TooltipIconButton.vue` render the bare
   trigger until first `pointerenter` or `focusin` (VueUse `useEventListener`, one `armed` ref), then
   mount `Tooltip`; same pattern later for dropdown and popover wrappers if the tooltip step proves out.
   Expected: about 1,100 fewer instances; first card about 35-65 ms earlier.
Combined expected: first card 565-595 to about 470-500 ms (13-20%). The fixer measures each fix A/B
and keeps a fix only when its median gain exceeds the base run spread (about 25-50 ms).
Risk: fix 1: first open of a lazy tab or dialog pays its chunk (about 10-40 ms local) unless prefetched;
specs that open a dialog right after boot may need to wait for it. Fix 2: tooltip content mounts on
first hover instead of at boot; `aria-describedby` already appears only while open (Presence), so a11y
is unchanged; UI specs that query a tooltip without hovering would break (none expected: content is
not in the DOM before open today either).
Files to touch: `apps/kira-space/frontend/src/App.vue` (C),
`apps/kira-space/frontend/src/workbench/tabViews.ts`, `apps/kira-space/frontend/src/workbench/modes.ts`,
`packages/theme/src/components/TextTooltip.vue`, `packages/theme/src/components/TooltipIconButton.vue`
(B by default: grant request at the gate, else handover of those edits to B).
Owner: C (App.vue), grants needed for the rest.

### A9 `TaskBoard.Recover` / `syncLiveStatuses` N+1

Verdict: no lever. 43 ms per boot at 200 tasks (P868-01): about 6-7% of cold start (66 ms `Build` +
about 580 ms to first card), below 10% and below 100 ms.
Cause, for the record: `internal/ade/recover.go:94-111` `syncLiveStatuses` loops `Tasks.ListLive()`
and per task `syncStatusWith` (`internal/ade/status.go:89`) runs `loadTaskCtx` (`BranchesOfTask`,
`GetTask`, `LatestRuns`) plus `statusKey`. One batched load per boot would remove the N+1 if task
counts grow by an order of magnitude.
Owner if reopened: Stream B (`internal/ade/recover.go`, `internal/ade/status.go`).

### A10 `review.markMany` 1,506 files (854 ms)

Verdict: lever (above 100 ms on a user wait; §2.18 target 600 ms open).
Cause: per file sequentially, `gitsession/incremental.go:656` `MarkFiles` to `markChunk` (685-710)
runs `prepareMark` (724-785, git reads per path), then `gitreview/store.go:330-402` `PutMany`
compresses each snapshot in a loop (339-346) with `flate.BestCompression`
(`gitreview/snapshot.go:53`). §2.18 split: compression 270 ms of 400 ms CPU.
Fix (pick one, in order of reach):
1. `snapshot.go:53` `BestCompression` to `DefaultCompression` (size grows a few percent on source
   text; decompression unchanged, so old rows stay readable).
2. `store.go:339-346`: compress the batch on `min(GOMAXPROCS, 4)` workers before the transaction.
3. `incremental.go:685-710`: run `prepareMark` for a chunk on a bounded `errgroup` (C-owned).
Expected: 1 alone about 854 to 650-700 ms; 1 + 2 about 550-600 ms (meets the §2.18 600 ms target).
Risk: 1 changes stored bytes (format unchanged); 2 and 3 add bounded goroutines in a write path that
already runs in one SQLite transaction; ordering of rows inside `PutMany` must stay as given.
Files to touch: `apps/kira-space/internal/gitreview/snapshot.go`,
`apps/kira-space/internal/gitreview/store.go` (Stream B);
`apps/kira-space/internal/gitsession/incremental.go` (Stream C).
Owner: B for `gitreview/*` (grant at the gate, else handover of fixes 1 and 2 to B); C for
`incremental.go`.

### A11 WebKit `ade-idle` memory delta

Verdict: no lever. Rerun `heap-ram` WebKit x3 (`load1` 0.80-0.95 at each world start), renderer RSS
`back - board`: ade-idle +48.8 / +59.3 / +68.8 MB (median 59.3, matches the measured +59.2); ade20
+38.3 / +43.4; ade200 +43.0 / +31.0. Repeated leave and return (ade20, ade200): +10 to +18 MB over two
more cycles in three runs and -22 MB in one, so RSS does not grow per cycle. JS heap `back - board`
from P868-08b is +0.9 MB (ade-idle) with DOM nodes back to 9,698 from 9,501.
Cause: the one-time jump is WebKit (WPE, software rendering) process memory on the second board
layout (backing stores, caches), not JS retained by the app; it does not grow with use. Against the
+33.4 [9.9] in §2.17 the JS heap did not move, so the gap sits outside app-retained memory.
Fix: none.

## Overlap with Streams A and B

Gate rule: a file listed by one stream only and owned by another goes to the lister if the owner's
list does not name it.
- `apps/kira-space/frontend/src/ade/v2/files/fileTreeModel.ts` (B by default): A3 fix 1. Grant
  request; else handover to B.
- `apps/kira-space/frontend/src/workbench/tabViews.ts`, `workbench/modes.ts` (B by default): A8 fix 1.
  Grant request; else handover.
- `packages/theme/src/components/TextTooltip.vue`, `TooltipIconButton.vue` (B by default): A8 fix 2.
  Grant request; else handover.
- `apps/kira-space/internal/gitreview/snapshot.go`, `gitreview/store.go` (B by default): A10 fixes
  1-2. Grant request; else handover.
- `apps/kira-space/frontend/src/ade/v2/panel/AdeWorkflowBlock.vue`, `panel/AdeStepBlock.vue` (B by
  default): A7 fix 3, handover only (not on C's list).
- Stream A: no overlap. A8 changes only how `App.vue` imports `MobilePairingDialog.vue` (A-owned
  file, not edited).
- Shared files: none needed (no i18n key, binding or contract change).
Not touched although on the call paths: `packages/workbench/src/behaviour/match.ts` (B),
`ade/v2/review/useReviewCode.ts` (B), `packages/git-core/src/store/shaTable.ts` (B),
`internal/ade/{recover,status}.go` (B).

## Ordered fix list

Order: largest user-visible gain first, C-only files before granted ones. Each line: item, files to
touch (owner).
1. A1 review filter at 50k: `packages/git-ui/src/components/review/ReviewView.vue`,
   `packages/git-ui/src/components/FileTree.vue`, `packages/git-ui/src/lib/fileTreeModel.ts`,
   `packages/git-ui/src/lib/folderReview.ts` (C).
2. A4 graph probe shas: `apps/kira-space/tests/perf/graph-scroll.spec.ts` (C); then re-measure graph
   first rows; record the app number.
3. A7 board push fixes 1-2: `apps/kira-space/frontend/src/ade/v2/plan/AdeTaskCard.vue`,
   `apps/kira-space/frontend/src/ade/v2/plan/AdeBranchRow.vue`,
   `apps/kira-space/frontend/src/ade/v2/board/calendar.ts` (C).
4. A8 startup fix 1, entry split: `apps/kira-space/frontend/src/App.vue` (C),
   `apps/kira-space/frontend/src/workbench/tabViews.ts`, `apps/kira-space/frontend/src/workbench/modes.ts`
   (grant from B).
5. A8 startup fix 2, lazy tooltips: `packages/theme/src/components/TextTooltip.vue`,
   `packages/theme/src/components/TooltipIconButton.vue` (grant from B).
6. A3 ADE tree expand at 50k: `apps/kira-space/frontend/src/ade/v2/files/AdeFileTree.vue` (C),
   `apps/kira-space/frontend/src/ade/v2/files/fileTreeModel.ts` (grant from B).
7. A10 markMany: `apps/kira-space/internal/gitsession/incremental.go` (C),
   `apps/kira-space/internal/gitreview/snapshot.go`, `apps/kira-space/internal/gitreview/store.go`
   (grant from B).
Handover to B (not in C's list): A7 fix 3, `apps/kira-space/frontend/src/ade/v2/panel/AdeWorkflowBlock.vue`,
`apps/kira-space/frontend/src/ade/v2/panel/AdeStepBlock.vue`.

## Rejected levers

- A2 review `FileTree` scroll at 50k: flick p50 17 ms, p95 17 ms, 0 frames over 50 ms at `load1` 0.00
  (recorded 34-36 ms was contention).
- A3 at 5k: N-dependent cost 14 ms of 113 ms; the rest is the fixed fetch and mount path.
- A4 graph first rows in the app: 5.3 s of 5.7 s is the probe's colliding fake shas; with one chunk
  held, 344 ms; Go first chunk 180 ms.
- A5 fswatch new-tree: watcher code 0.17 s CPU for 20,000 files (about 8 µs per file), 55 ms settle
  after the last write; the 2.3 s is the test's own `os.WriteFile`.
- A6 review duplicate calls: 1.7-11.6 ms per duplicate, concurrent, below 16 ms and 100 ms; cause
  recorded (app, not mock) for a later cleanup.
- A9 `Recover` N+1: 43 ms, about 6-7% of cold start (below 10%, below 100 ms).
- A11 WebKit `ade-idle` RSS delta: +59.3 MB once, not growing per cycle; JS heap +0.9 MB.

## Coverage

- Entry chunk and pre-card long tasks, module attribution: A8 (lever).
- Board re-render on one title change: A7 (lever).
- Review window `review.comment.list` / `review.fileDiff` duplicates, mock vs app: A6 (app; no lever).
- ADE tree expand 5k / 50k: A3 (lever at 50k, no lever at 5k).
- Review `FileTree` filter and scroll at 50k: A1 (lever), A2 (no lever).
- fswatch new-tree 2.3 s: A5 (no lever, probe metric).
- `Recover` / `syncLiveStatuses` N+1 43 ms: A9 (no lever).
- Graph first rows 4.8-5.1 s: A4 (probe defect; probe fix only).
- WebKit `ade-idle` memory +59.2 vs +33.4: A11 (no lever).
- `markMany` decision: A10 (lever, reopened; 854 ms against the 600 ms §2.18 target).

## Measurement notes

All runs under `flock /home/user/kira-space/.claude/worktrees/.heavy-run.lock`, started after
`load1 < 1.0` was read under the lock (Stream B's load loops held it between runs).
- Startup profile x5 and ADE tree expand at 50 / 5,000 / 50,000: `load1` 0.95 at start, 1.66 at end.
- Review filter and flick at 5,000 / 50,000: `load1` 0.00 at start, 0.58 at end.
- fswatch x3 with `-cpuprofile`: 0.91 / 0.92 / 0.85; graph probe: 0.78-0.81.
- Board push profile and trigger probe: 0.89 / 0.98; startup instance count: dev bundle, same lock.
- WebKit `heap-ram` x3: 0.80-0.95 per world start (one at 2.18 and 1.63 for the first ade20 and ade200
  runs; their numbers sit inside the other runs' range).
Profiles are CDP samples at 100 µs; profiled ms read about 1.7x unprofiled wall. Probe specs and the
sourcemap build were scratch; `frontend/dist` was rebuilt with `bun run build:test` afterwards.

## Fixer results (Stream C)

Method: base build and fix build, same command, A/B interleaved, dist swapped per run; `load1` read after taking
the machine lock was 0.9-1.0 at the first run of each series, later runs 1.5-3 (other streams). Medians [min-max].
Numbers and commands: `docs/PERF.md` section 2.20.

- A1 kept (`32ad87b4c`): 50k filter, until filtered rows show, 1261 ms [1055-1296] to 316 ms [281-332], 5 runs.
  Debounce is `TIMING.search` (150 ms, the lint rule bans numeric delays); first series with 120 ms: 1211 to 264 ms.
  Probe gained `REVIEWUI filterShown` (the old `filter` metric stops at two frames and would hide a debounce).
- A4 kept (`513360e64`): graph first rows 4.8-5.1 s to 0.71 / 1.02 / 1.21 s (3 runs, `load1` 0.95-2.2). No app change.
- A7 reverted, no gain. Fixes 1-3 implemented (`keepEqual` computeds in `AdeTaskCard`/`AdeBranchRow`, cached month and
  weekday names, `AdeRunLine` split out of `AdeStepBlock`, action button moved into the step block). Dev bundle
  component updates per push, 200 tasks: 392 base, 338 with fixes 1-2, 254 with fix 3 (identical in 3 runs). Minified
  bundle, 5 runs: emit to settled 69.7 [57.2-70.1] / 68.1 [56.1-70.3] / 59.8 [55.9-69.5] ms; main-thread ms per push
  (CDP `TaskDuration`) 38.0 [34.0-42.4] / 39.7 [29.8-43.7] / 37.2 [35.1-41.9]. First series at `load1` 0.94:
  59.1 / 59.0 / 58.1 ms. The avoided updates are vnode diffs without DOM change; time did not move beyond the
  spread. Reverted per rule (patch not kept). The probe keeps `mainThreadMsPerPush` (`154b2a831`).
- A8 fix 1 kept (`8b268a794`): entry chunk 4.3 to 3.0 MB; DCL 277 to 236, FCP 474 to 428, shell 458 to 412, first card
  771 [729-784] to 730 [724-740] ms (4 runs x 9 reloads). Run ranges of DCL, FCP and shell do not overlap; the first
  card gain (41 ms) sits inside the base spread (55 ms) and is smaller than the 40-55 ms predicted for the card
  alone. Kept on the non-overlapping shell and DCL moves plus the median card shift.
- A8 fix 2 reverted, no gain: tooltip content mounted on first open. 8 interleaved runs against fix 1: first card
  722 [655-758] against 710 [677-750] ms, shell +20 ms, DCL +11 ms. A bare-trigger-until-hover variant was not built:
  re-parenting the slot into `Tooltip` recreates the trigger element, which drops focus when armed by `focusin`.
- A3 kept (`4b9907099`): 50k expand 438 [361-469] to 327 [305-380] ms, settled 462 to 373; all 5 pairs faster. 5k
  190 to 184 ms (unchanged). `load1` 1-3, so the base reads higher than the idle 310-320 ms of the analysis; the gain
  equals the base spread, kept on the 5 of 5 paired result and the removed work (sort plus proxy reads).
- A10 fix 1 kept (`6c8e968bf`): `markMany.half` 897 [746-931] to 697 [629-729] ms, 5 runs, test binaries of the same
  `TestReviewPerf`. Fix 2 (4 compression workers in `PutMany`) reverted, 686 [639-803] ms on top, no gain. Fix 3
  (`prepareMark` on an `errgroup`) not tried: 600 ms target still missed at 0.70 s; it holds path locks across a
  git-reading loop and was ranked last.

## Result draft

P868 Stream C. Kept: review filter folds once after the typing pause (50k: 1261 to 316 ms), graph probe shas fixed
(first rows 5 s to about 1 s, probe defect only), startup entry chunk split (4.3 to 3.0 MB, DCL/FCP/shell 40-50 ms
earlier, first card about 40 ms), ADE tree expand sorts once (50k: 438 to 327 ms), review snapshots compress at the
default level (`markMany` 1,506 files 897 to 697 ms, 600 ms target still missed). Reverted for no gain beyond noise:
board push re-render fixes (component updates 392 to 254, time unchanged), lazy tooltip content, parallel snapshot
compression. No lever: A2, A5, A6, A9, A11. Details and commands in `docs/PERF.md` section 2.20.

## Handover: integration pass

No open item. Streams' C work needed two integration edits: `internal/agentsandbox` and
`mobileweb` dedup (family counts) are A's, not C's. Verified on the combined tree; see
`P866-P868-batch.md` "Integration".
