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

## States added by d1276429bf (981, 75 accepted)

Settings panes, data editors and write dialogs: 11 states, 981 unaccepted differences. Geometry 496, node on one side
283, paint 161, text 41.

| state | count |
|---|---|
| `data-writes--document-editor` | 260 |
| `data-writes--data-grid-staged` | 166 |
| `git-dialogs--git-worktree-refusal` | 154 |
| `data-writes--console-explain` | 118 |
| `data-writes--redis-string-edit` | 90 |
| `data-writes--redis-string-key` | 67 |
| `settings-panes--settings-cli-tools` | 55 |
| `settings-panes--settings-file-types` | 25 |
| `settings-panes--settings-about` | 23 |
| `data-writes--s3-upload-dialog` | 19 |
| `git-dialogs--ade-force-push` | 4 |

Same causes as above: `main-panel` takes its frame's paint (30), GPUI-only frame wrappers (title bar, split panes, 6
each), `window-title` (11), GPUI-only `tooltip-trigger` (22). New to look at: `editor-line` x offset (+47, 10) and text
colour `#1b1b1e` on GPUI (6), likely copies stated for specs and drawn elsewhere. Not verified.

## After the fixes (149 states, 10,358)

- 138 old states: 11,461 to 9,377. Hidden hover actions 667 (comparer). The rest is ADE plan and links geometry:
  day head height and gaps, head title row, branch row second line, PR glyph size, links title and row padding,
  related-links border. Part also came from fixes merged from origin.
- 11 new states: 981, unchanged.
- Gallery states: 1,930, not addressed.

Latest run, after merging origin (157 states, 10,594 unaccepted, 0 dead rows, 0 dumps missing): 138 old states 7,372
(origin's approval card, data font and row density fixes took about 2,000), gallery 1,930, the 11 states above 981,
8 new `approval-kinds` states 311 (db exemption 169, script run 55, task create 56, worktree prepare 31; not
triaged).

Left, seen while fixing:
- ADE day band: the web puts history and warnings inside `ade-band-drop`, GPUI puts them above it. Moving them changes
  drag geometry.
- `ade-tag` ink (32): the mark reads the ink outside its own element.
- `ade-task` radius and border, `main-panel`: locked testhost, above.

## `gallery.spec.ts` "controls"

`text no mark records: "No environment"`: the gallery's `picker_trigger` sample passed a raw string child. Product
callers pass marked `text(…)`. Gallery-only bug. Fixed.

The widget spec `controls.spec.ts` also failed on GPUI (4 spinners, wants 3) since 9fc6dca209: a `spinner_line`
sample on the controls page had no web twin. Moved to the panels page. All 100 widget specs pass.

## By-eye pass

Rule: a clear difference, about 4px or more, gets fixed; the rest is accepted. List, fixes and accepted classes:
`look-compare-fixes.md`.

| | states | unaccepted | accepted | dead rows |
|---|---|---|---|---|
| before (4610b96673) | 195 | 14,110 | 1,483 | 1 |
| after | 195 | 13,903 | 1,490 | 0 |

- Accepted classes are judged on the pictures and written in `look-compare-fixes.md`. They have no
  `accepted.ts` rows, so the count stays high.
- Of 13,903: gallery 1,880 (fixture difference), `colour-band--*` 844 (repeats), node on one side 2,847,
  geometry 5,385.
- The count barely moves: most fixes are a few boxes, and the walker and wrapper artefacts above dominate it.
- The dead row (`automations-panel--run-dialog` root height) is deleted.
