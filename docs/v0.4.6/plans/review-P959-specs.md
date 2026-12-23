# Review: P959 converted specs

Base `dbcfcd4ac`, pin `a8b3cf67a`. Scope: every converted spec and support file under `tests/ui` and `testing/ui`, every
`compare.ts` failure and note, every fate in `P959-web-only.md`, `P959-gpui-gaps.md`. Not in scope: driver, Rust host, guards.

Method: ran `compare.ts dbcfcd4ac`: 328 files, 41 failures, 674 notes, exit 1. Judged each failure against old text. Normalised both
trees with a throwaway AST script (parts expanded to web selectors, `scroll`, `style`, `webEval`, `settle` unified) and read whole
remaining diff. A second script listed each `part()` used only under count 0 or hidden claims. `tests/visual` was skimmed.
No spec run, no build, no GPUI run: GPUI outcomes below come from reading driver code.

Paths are under `apps/kira-space/tests/ui/`. State of every finding: open.

6 Important, 3 Minor.

**Web claims: no real weakening found.** All 41 compare failures are equivalent rewrites on web. Loss is on GPUI side: `@web` tags take
whole tests off GPUI for one browser-only read. 166 tags exist where plan counted 91 tests. Plan says a drop in user-visible claims is
not a reason for a tag. C1 to C5 share one fix: keep test untagged with its neutral claims, move only named browser read into a small
`@web` test beside it, correct its row in `P959-web-only.md`.

## Important

### C1. Contract claims leave GPUI for one browser-only line

These tests check args or text shared with backend half of same scenario. GPUI loses its frontend half.

| Location | Claim lost on GPUI | Only browser part |
|---|---|---|
| `studio/e2e-kept-expiry.spec.ts:117` | retention patch args | `field.blur()` |
| `repo-config-file.spec.ts:47` | file text shown, Save disabled, load args, Save args with loaded hash | `expectHighlighted` |
| `repo-config-form.spec.ts:51` | form edit lands in YAML with its comments | `expectHighlighted` |
| `studio/dbmcp-approval.spec.ts:271` | body scrolls, divider state, toggle and origin stay in view | `scrollBodyToEnd`, `editorOverflows` |
| `studio/tab-switch-retention.spec.ts:73` | no reread of schema and history after six minutes | `clock.setFixedTime` |
| `capture.spec.ts:119` | title focus, key replaces title, `captureReady` args | selection range read |

- Restore: press Tab in place of `blur()`. Split `expectHighlighted` out. For approval use `scroll()` on body. For clock pass
  `clockTime` to `relaunch()` and keep `fastForward`. For capture keep focus and "typing `x` leaves `x`", which proves selection.

### C2. Proof markdown and diagram tests are tagged with no browser-only construct

`studio/proof-markdown.spec.ts:70,95,110,194`, `studio/proof-window.spec.ts:86,142`

- Lost on GPUI: table headers and cells, bar count, pie slices, flowchart and sequence labels, HTML shown as literal text, tab order,
  literal data, long value fits its cell. Bodies use roles, `part('diagram-*')`, `part('rich-*')`, `data-diagram-type`, boxes and
  `scroll()`. All are neutral. Written reasons ("DOM of the Mermaid svg", "absence of DOM elements") no longer match code.
- Restore: drop tag on all six. Keep it on `:134`, `:156`, `:266` and clipboard or selection tests.

### C3. Plan board tests lose behaviour for a border, ellipsis or gap read

- `ade-v2-plan.spec.ts:542`: `aria-current` moves between cards, branch row opens Main tab, span click selects its task. Only border
  widths and `outline-style` need a browser.
- `ade-v2-plan.spec.ts:206`: step, progress, span, title and tooltip text. Only `text-overflow` and `white-space` need it.
- `ade-v2-plan.spec.ts:824,868`: day bar geometry against heading and last row, each date once. Only radius and DOM scan need it.
- `ade-v2-plan.spec.ts:731`: branch tooltip opens with chip, base and compact list. Only `row-gap` needs it. Name says "plan colours",
  body reads none.
- `ade-v2-task-row.spec.ts:69,341`: edge and band colours, fixed columns, hover moves nothing. Only outline, border widths, `--band` and
  one `text-overflow` need it.
- `ade-v2-task-panel.spec.ts:211`: Main tab rows share one grid (boxes). Only `min-height` needs it.
- `ade-v2-notes.spec.ts:319`: no Show more, header and body share one inset, entries at most 4px apart. Only `padding-top` needs it.
- `ade-v2-proof-chain.spec.ts:157`: diagram step is not clipped, by `scroll()` and boxes. Only `overflow` needs it.
- Restore: split as above. Colour and size reads stay neutral: GPUI `style()` serves `color`, `background-color`, border colour, `width`, `height`.

### C4. Kept-graph tests drop scroll, selection and request counts for a DOM node tag

`repo-graph-keep-state.spec.ts:81,171,188,216,241,265`

- Lost on GPUI: scroll offset and selection survive a file open, detail pane stays open, no second `app.init` or `graph.stream`, hidden
  refresh runs once on show, date format reaches mounted graph, closing workspace removes graph. `data-p342` and `data-p343` tags prove
  same DOM node only.
- Restore: untag all six and drop tag read into one `@web` test. `:81`, `:171`, `:216` already
  claim unchanged request counts, which prove "kept" on both apps; add same counts to `:188` and `:265`.

### C5. Title bar metrics and commit detail tests lose their text claims

- `window-chrome.spec.ts:154`: CPU, memory, 12 table cells, row order, tooltip hint. Only `font-family` read and
  `--kira-bg-elevated` probe need a browser.
- `window-chrome.spec.ts:77`: title text, first in bar, no overlap with switcher and actions, title not cut. Only
  `--wails-draggable` and `padding-left` need it.
- `repo-commit-meta.spec.ts:39`: Show more, full body, trailers, identities, refs, sha, pane grows. Only `overflow-y` needs it.
  Test name also claims "the pane scrolls": `scroll()` can prove that on both apps.
- Restore: split as above.

### C6. Absence claims over a part no test ever expects to see pass on GPUI

- `studio/api-ui-consistency.spec.ts:38` (`side-empty`), `studio/approvals-exec-layout.spec.ts:122` (`field-sr-label`),
  `consistency.spec.ts:260` (`error-tone`), `studio/cell-editor.spec.ts:710` (`native-datetime-input`),
  `ade-v2-review-deleted.spec.ts:78` (`diff-char-delete`), `repo-graph-branch-order.spec.ts:41,96` (`graph-edge-dashed`),
  `studio/api-ui-consistency.spec.ts:647` (`editor-find-match`), `ade-terminal-lazy.spec.ts:30` (`terminal`).
- What got weaker: web selector was a real class. GPUI selector is a mark id. App that never emits mark passes count 0, even with
  element drawn. No positive claim on same part exists in these suites, so nothing fails when mark is missing.
- `P959-gpui-gaps.md:3` says each gap "throws or fails on GPUI, never passes". That is wrong for these. Blank run catches only a test
  that passes whole, and other claims in these tests fail there.
- Restore: add one positive claim per part where part does show, or claim a present state instead (icon tone by colour, absent error
  tone by `data-tone`). Correct gaps line and list these parts there. Where web-only concept has no GPUI form (`field-sr-label`,
  `native-datetime-input`), say so in a written fate.

## Minor

### C7. More tags wider than their browser read

Same fix as C1. Neutral claims lost are smaller or partly covered elsewhere.

- `studio/autocomplete.spec.ts:152` (Escape reverts filter; only `text-state-on` class and blur), `:372` (both popups render; only
  `font-family`).
- `studio/tabs.spec.ts:143` (tab strip scrolls; only `overflow-x`).
- `studio/api-ui-consistency.spec.ts:338` (variable hovers and completes; only token colour).
- `studio/leaks.spec.ts:172` (connection delete clears tree; only retention hooks).
- `studio/approvals-exec-layout.spec.ts:260` (toggle at value edge; only `text-transform`), `studio/approvals-sections.spec.ts:83`
  (field in same column; only `display`).
- `studio/ui-leftovers-docker-automations.spec.ts:35,154` (ANSI text shows, `part('ansi-span')` exists; only `style` attribute, a
  `color` read does it).
- `studio/sqs-poll-visibility.spec.ts:91` (opening tab reads nothing, one Poll reads once; only window focus events).
- `repo-graph-columns.spec.ts:82,140,186` (columns, no SHA cell, row height, date click; only canvas text width, `font-size`, `cursor`).
- `studio/control-sizing.spec.ts:93,123,181,205,222,347,404` (control heights equal; only root variable read, a literal px does it).
- `capture.spec.ts:139` (pushed item refocuses its title; only selection range and `blur`).
- `ade-v2-plan.spec.ts:666` (colour limits; only class probe).

### C8. Clipboard tests are tagged for write history they do not need

`operations.spec.ts:284,415`

- Claims are text of last write after each menu click. Neutral `lastClipboardWrite` carries it. Listed reason, "history of clipboard
  writes", is a helper choice.
- Restore: assert last write after each click, untag both.

### C9. Two card layout loops skip a card with no box

`ade-v2-task-row.spec.ts:162,181`

- `if (outer && inner && …)` and `addBox && headBox ? … : null` treat a null box as a pass. Old code measured every element: a hidden
  add button gave right edge 0 and, in second test, a large gap, so old web result was also a pass. GPUI is where it matters: a mark
  with an empty box is skipped unseen.
- Restore: throw on null box, as `boxOf` does.

## Checked, no finding

- 41 compare failures: helper moves, `evaluate` to `boundingBox`, `scroll()` or attribute reads, route swallow to `hold: true`
  (`grpc`), probe to literal colour (`repo-graph-toolbar`), type renames. Same claim, same expected value.
- Class to attribute: `aria-selected` in `RepoList` and `CommitGrid`, `aria-pressed` on toggles, `data-tone` on Docker buttons,
  `data-spinning` on `Spinner`. Each is bound to same state, or sits on same element, as old class. Negative forms kept.
- Blind spots named by H3 and H4 of harness review: no `toBe` turned into `toContainText`, no lost click, no changed local constant,
  no read replaced by a constant, no lost helper, no raised timeout, no changed `settle` time.
- `hover({ force: true })` on wrapped buttons (`ade-v2-review`, `-review-open`, `-review-uncommitted`, `-panel-forward`): replaces a
  parent hover. Each is followed by a tooltip text claim, which fails when pointer lands elsewhere.
- Changed locators under count 0: `toolbar-columns` dot, sort indicators and `.no-rows` have a positive claim beside them.
  `.monaco-hover` ancestry, approval box ancestry and gRPC delete inside a button hold same relation top down.
- `noteGeometry` now walks lines, not notes: each caller claims exact count or exact line list, so a stray note fails.
- `repo-graph-badges` label locator: first child that is not `badge-icon` is label in `refBadges.ts`; trailing check comes after it.
- Primary key row by `[disabled]` (`studio/tooltips.spec.ts:101`): tooltip text still proves which row it is.
- `getAttribute(…).catch(() => null)` in list helpers: null lands in an equality claim, so it fails.
- `notes` bad link by text: `href` read is not a mark attribute, so GPUI throws, not passes.
- `[data-testid="grid-cell"]${part('grid-cell-selected')}` pairs: already H2 in harness review.
- Tags that belong: budgets, perf, slick-grid layers and trace, focus rings, `::selection`, `::after`, fonts, native paste, clipboard
  image, `MonacoEnvironment`, Linux user agent group, `offline` event, blur and focus sync.
- `tests/visual`: `webPage` and `webLocator` casts only, no dropped action seen.
