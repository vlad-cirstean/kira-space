# Look compare triage

Input: `specs/look/compare.ts` over the dumps of 5133a63f1f. 138 states, 198,950 values, 11,461 unaccepted, 1,203
accepted, 0 dead rows, 0 dumps missing.

## CI and history

- CI never runs the compare. `.github/workflows/pr.yml` (`ui-extra`) runs `compare.ts --self-check` only. No job
  draws the GPUI dumps.
- The compare was never green. Script added at 082cd04e5b (2026-12-24). Recorded totals since: 16,914 (review of
  P965), 16,440 (P962), 15,862, 11,461. No commit to bisect. Green needs a chapter of work, not a revert.

## By cause (11,461)

Gallery states (`gallery--*`): 1,931.
- The GPUI gallery lays widgets in wrapping rows. The web twin stacks them. GPUI lacks the `app-root` and
  `gallery-<page>` wrappers. Web pages scroll to 1,288 px, the GPUI window is 960 px. Fixture difference, not a
  product difference: geometry 688, node on one side 544, paint, font, string 382, text on one side 317.

Screen states: 9,530. `colour-band--*` repeats other screens and counts 1,310 of them.
- Comparer artefact, hidden hover actions: 667 (measured). GPUI records them with `hidden`, the web's
  `display: none`. The comparer ignored `hidden` and listed each as GPUI only.
- Walker artefact, wrapper mark takes its child's paint: about 610. `ade-task`, `main-panel`.
- Walker artefact, web part names: `window-title` 64 plus others. `parts.ts` names any `span.font-medium`
  `window-title` on the web; GPUI marks only the task bar.
- Walker artefact, terminal: 122. The web terminal is a canvas and records no `terminal-row` text.
- Node on one side only, rest: about 1,100 (mostly GPUI only). Mostly wrappers one side names (title bar, split
  panes, table parts). Each needs a check that both draw it. Not all verified.
- Real or unsorted differences: about 6,900 (geometry about 4,700, paint, font, string about 1,500, text on one side
  about 340). Cascades inflate geometry: one 2 px day head shifts every card under it.

## Needs a spec-locked change (not done)

- `kira-testhost/src/tree.rs`: a mark around a same-sized painted child gets the child's fill, borders and radius.
  Only the fill can be disowned (`data-ground=parent`). Needs the same for borders and radius (`ade-task`,
  `main-panel`, `ade-status-cell`), or paint owned by the innermost mark.
- `packages/workbench/src/testing/ui/driver/parts.ts`: scope the `window-title` selector to the task bar.
- `lookTree.ts`: record the web terminal's row text, or the compare must skip it.
- Gallery: aligning needs the web twin under `testing/ui/driver/gallery` or the GPUI gallery to match layout and
  wrappers. Pick the GPUI side, it is not locked, apart from marks under `kira-ui/src/mark`.

## `gallery.spec.ts` "controls"

`text no mark records: "No environment"`: the gallery's `picker_trigger` sample passed a raw string child. Product
callers pass marked `text(…)`. Gallery-only bug.
