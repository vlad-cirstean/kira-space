# P801 Part 2 plan: SlickGrid 6 upgrade

Opus plan. Base: `8ccdbd834` (`chapter/v0.3.29`, P801 Part 1 Result). Target: `slickgrid` 5.20.2 to
6.0.0 (npm latest, published 2026-11-10, no newer 6.x at plan time; re-run `npm view slickgrid
versions` at implementation start and take a newer 6.0.x patch if one landed, record it in Result).

Discovery: app side through `codegraph_explore` (KiraSlickGrid subclass and its two hosts,
CommitGrid, gridHostShared, scrollVelocity, selectionModel, columns.ts constants, onColumnsResized
readers); CSS, test selectors and import lines (not in the index) through Grep. Library side read
from the npm tarballs of both versions (`npm pack slickgrid@6.0.0`, `@5.20.2`: `src/slick.grid.ts`,
`src/slick.core.ts`, `dist/types/slick.grid.d.ts`, `dist/styles/css/slick.grid.css`) plus the
upstream guides `6pac.github.io/SlickGrid/migration/v6` and `/in-depth/pinning-sticky`. Line
numbers `v6:N` below are `src/slick.grid.ts` of 6.0.0.

## 1. v6 facts that matter here

- F1 Frozen panes gone (PR #1302). One viewport `_viewportNode` (`.slick-viewport
  .slick-viewport-top .slick-viewport-left`, v6:920), one canvas `_canvasNode` (`.grid-canvas
  .grid-canvas-top .grid-canvas-left`, v6:934), one header `_headerScrollerL` inside new wrappers
  `.slick-header-root > .slick-header-container > .slick-header` (v6:823-855) and
  `.slick-content-root` (holds header-row, top panel, viewport). Each row is one DOM node: no
  per-pane row clone. Gone: `.slick-pane*`, `.slick-viewport-right`, `.grid-canvas-right`,
  `_canvasTopL/_canvasTopR`, `canvasWidthL/R`, `hasFrozenColumns`, `setPaneFrozenClasses`,
  `_getContainerElement`, `frozenColumn` option. `getViewports()`/`getCanvases()` return one entry;
  `getCanvasNode()`/`getViewportNode()` ignore arguments.
- F2 Replacement is `pinning: { columns: { left: N } }` / `Column.pinned` / `Column.sticky`. Any
  configured docking switches the grid to proxy mode (`activateSingleViewportLayout`, v6:9933):
  horizontal scroll moves to a separate `.slick-docking-horizontal-scroller` below the body, the
  viewport gets `overflow-x: hidden` (v6:5105), the canvas and header are moved by
  `translate3d(-x)` set from JS (`scrollToX`, v6:8254-8281), and horizontal wheel input only works
  through SlickGrid's wheel handler, which `preventDefault`s in docking mode (v6:4403-4431).
- F3 Plain mode (no docking) keeps the viewport as both scroll owners (`setScroller`, v6:6882):
  native compositor scroll on both axes. `scrollToX` still writes
  `transform: translate3d(-x)` on `_headerL` (`.slick-header-columns`) and `_headerRowL` on every
  horizontal scroll (v6:8270-8273), where v5 wrote `scrollLeft` on the header scroller.
- F4 `Column.alwaysRenderColumn` (column.interface.ts:34) exempts a column from horizontal cell
  culling (v6:5608, 5622, 6531). Without it, column 0 is culled once scrolled past the overscan;
  v5 never culled the frozen gutter.
- F5 Rows are positioned with `transform: translateY(Npx)` always (v6:10897);
  `rowTopOffsetRenderType` removed. Studio grids used v5's default `top`.
- F6 `scrollRenderThrottling` default 10 to 0 (large vertical jumps render synchronously).
  Horizontal scroll renders on the next rAF (`enqueueSingleViewportRender`) and only once
  `|scrollLeft - lastRenderedScrollLeft| > 0.8 * viewportW` (v6 `_handleScroll`); v5 rendered
  synchronously at 20 px. v6's own `getRenderedRange` pads a full viewport width per side, so its
  threshold is safe for v6 defaults, not for KiraSlickGrid's `OVERSCAN_PX` = 560 clamp.
- F7 Still present, same shape: `getRenderedRange`/`getVisibleRange` return
  `{ top, bottom, leftPx, rightPx }` (`CellViewportRange`); `render()` calls
  `this.getRenderedRange()` once (v6:6830); `setScroller`, `_headerScrollContainer`,
  `_viewportScrollContainerX/Y`, `createCssRules`, `removeCssRules`, `applyColumnWidths` (now reads
  `columnPosLeft[i]`, hidden width 0), `cellHeightDiff`, `canvasWidth`, `uid`,
  `internalScrollColumnIntoView(left, right)`, `handleActiveCellPositionChange`, `_handleScroll`,
  `lastRenderedScrollLeft`, `enqueueSingleViewportRender` (all protected in `dist/types`).
  `destroyAllElements` renamed `destroyElementReferences`.
- F8 Two v5 bugs KiraSlickGrid works around are fixed upstream: `BindingEventService.bind` stores
  and `unbind` passes the capture option (`slick.core.ts` bind/unbind), so the document capture
  `scroll` listener is removed on destroy; `destroy()` sets `initialized = false` (grid destroy,
  after `unbindAll`).
- F9 CSS: `.ui-state-default` to `.slick-state-default`, `.ui-widget-content` to
  `.slick-widget-content` (PR #1313). `slick.grid.css` grows from 4.3 KB to 14.5 KB: header columns
  are flex items (`.slick-header-columns{display:flex}`,
  `.slick-header-column.slick-state-default{display:inline-block;...;box-sizing:content-box!important;
  height:16px;padding:4px;z-index:1}`), `.slick-header-root,.slick-content-root{position:absolute;
  overflow:hidden;width:100%}`, docking rules (inert in plain mode).
- F10 `mixinDefaults` default false: grid applies defaults to copies of column objects. Both Studio
  hosts already read widths back via `grid.getColumns()` (SlickGridHost.vue:1368,
  ConsoleSlickGrid.vue:424), so no change unless the audit in C4 finds an identity compare.
- F11 Behaviour additions: `onContextMenu` also fires on empty canvas with `{row:-1,cell:-1}`;
  keyboard reads `e.key`; F2 opens the active cell's editor; SlickGrid writes `aria-rowcount`,
  `aria-rowindex`, `aria-colindex`, `aria-selected`; `SlickEvent.unsubscribe()` with no argument
  removes every handler (no repo caller on a SlickEvent; the `unsubscribe()` hits are Pinia/store
  code).
- F12 Zero runtime dependencies: `sortablejs` leaves the lockfile. No repo import of `sortablejs`;
  `vue-draggable-plus` bundles its own copy and needs only `@types/sortablejs` (stays).
- F13 Engines `node ^20.19.0 || >=22.12.0`; sandbox Node 22.23.5. ESM only (repo already imports
  ESM).

## 2. Design

### D1 Plain grid, no v6 pinning (keeps UX identical)

The data and console grids stay in plain mode: no `pinning`, no `Column.pinned/sticky`. Reason: v6
pinning (F2) replaces native compositor horizontal scrolling with JS transforms, a separate
horizontal scrollbar below the body and SlickGrid's wheel handler, which quantizes vertical wheel
deltas to `deltaY * rowHeight` and was turned off on purpose (`enableMouseWheelScrollHandler:
false`, SlickGridHost.vue:2098-2104: real-Mac trackpad momentum loss). P182's contract (header and
gutter move with the data in the same compositor scroll) is only kept by native scrolling.

The P182 mechanism is rebuilt for one canvas:

- D1a Sticky header (P182 stage 1, carried over). `setScroller` override still prepends
  `_headerScrollContainer` (`.slick-header`) into the viewport, adds `kira-sticky-header`,
  `kira-scroll-viewport`, and `kira-scroll-pane` (now on `.slick-content-root`), and keeps the
  `getBoundingClientRect` shim (re-verify that v6 still measures the viewport through
  `Utils.height`/`Utils.offset`/`getBoundingClientRect`; drop the shim only if no v6 read needs it,
  record which). The empty `.slick-header-root` stays; its height is 0, so v6 writes
  `contentRoot.top = 0`.
  New: neutralize F3's header transform. CSS
  `.kira-sticky-header .slick-header-columns { transform: none !important }` (biome-ignore comment
  like the existing `!important` rules: SlickGrid writes it inline on every horizontal scroll). No
  per-scroll JS write. The header is natively scrolled with the viewport, so the transform would
  double-shift it.
  `.slick-header`, `.slick-header-columns`: `overflow: clip` (not `hidden`: a `hidden` box is a
  scroll container and would capture the sticky corner, D1b). Keep `will-change: transform` on
  `.slick-header-columns` only if the C5 perf run shows no loss without it; otherwise keep as is
  (P162 D2, tooltips containing block).
- D1b Sticky gutter, per row (replaces P182 stage 2's re-homed gutter canvas, which needs a second
  canvas v6 no longer has). Gutter column (`gutterColumn`, gridHostShared.ts:21) gains
  `alwaysRenderColumn: true` (F4). CSS on `.kira-sg .slick-cell.kira-gutter`: `position: sticky;
  left: 0; right: auto;` explicit `width` (GUTTER_WIDTH minus the cell's horizontal border/padding
  box, or `box-sizing: border-box` plus `width: 56px` from a `--sg-gutter-w` property set in
  `createCssRules`), `z-index` above data cells (rows are stacking contexts via `contain: layout`,
  so the z-index stays inside the row), opaque background (already `--kira-bg-elevated`). The
  `.r0` rule must not apply to the sticky gutter (`right: auto`). Header corner: the gutter header
  cell (`[data-id="__kira_gutter"]`, or a `headerCssClass: 'kira-gutter-header'` added in
  `gutterColumn`) gets `position: sticky; left: 0` and a z-index above sibling header cells.
  Sticky inside a `translateY` row works (transform does not create a scroll container); verify in
  WebKit first (C2 gate).
  Cost note: P182's history lists "one sticky node per rendered gutter row (~50-100)" as the known
  downside it avoided; C5 measures it against P182's own gate.
- D1c `internalScrollColumnIntoView` override stays: band = `clientWidth - gutterWidth` while the
  container has `kira-sticky-gutter` (class now added in `createCssRules` when column 0 is the
  gutter, i.e. `columns[0]?.alwaysRenderColumn`). v6's own version subtracts only docked widths,
  which are 0 in plain mode.
- D1d Fallback if C2 or C5 fails: v6 pinning (`pinning: { columns: { left: 0 } }`) with an app wheel
  forwarder for `deltaX` only. Owner-visible (F2), so not taken without the owner (Q1).

### D2 Rest of the KiraSlickGrid subclass

- `createCssRules`/`removeCssRules`/`ensureColumnRules`: keep the shared append-only sheet and
  per-grid custom properties (ARCHITECTURE.md:144, WebKit restyle cost). Drop the
  `.slick-header-column{left:1000px}` seed rule (v6 header is flex, no absolute left). Keep
  `.kira-sg .slick-row{height}`, `.slick-cell{height}`, panel heights; add
  `.slick-headerrow-columns-root`/`.slick-footerrow-columns-root` height rules only if a host shows
  those rows (neither does: skip).
- `applyColumnWidths`: rewrite without `frozenColumn`, `canvasWidthL/R`, `--sg-pin-w`. For each
  column: `x = this.columnPosLeft[i]`, `w = hidden ? 0 : width`; `--sg-l{i} = x`,
  `--sg-r{i} = canvasWidth - x - w`; `--sg-scroll-canvas-w = canvasWidth`. Mirrors v6's own body
  (F7) minus docking. Keep the `rtl` passthrough (no caller sets it).
- `setPaneFrozenClasses` override, `kira-scroll-body` wrapper: delete.
- `bindAncestorScrollEvents` override and `ancestorScrollHandler`: delete (F8). The removal is
  verified by the existing teardown tests (slick-grid.spec.ts around :548, :680, :719), plus a
  check in C3 that `document` holds no SlickGrid `scroll` capture listener after destroy (WebKit
  has no `getEventListeners`; use the spec's existing post-destroy `document.dispatchEvent(new
  Event('scroll'))` no-throw pattern if present, else add that one assertion to the existing
  teardown test).
- `destroy`: keep the rAF cancel (a pending chase must not render a destroyed grid). Rewrite its
  comment: v6 now clears `initialized`, the cancel is plain teardown hygiene. Drop the shim cleanup
  only if D1a drops the shim.
- `getRenderedRange`: algorithm unchanged. Replace `this.getCanvasNode(1)?.clientWidth` with
  `this.canvasWidth` (one canvas; F1; also drops a layout read). Coordinates: v6 `leftPx/rightPx`
  are full-canvas pixels including the gutter, same space `canvasWidth` uses.
- New `_handleScroll` override (F6): `const moved = super._handleScroll(t); if
  (Math.abs(this.scrollLeft - this.lastRenderedScrollLeft) > 20) this.enqueueSingleViewportRender();
  return moved;`. Restores v5's 20 px horizontal render trigger so the 560 px column overscan never
  shows blank columns; uses v6's own coalesced rAF path. 20 px is v5's value, not new tuning.
- Class doc comment: rewrite the "Re-check on a slickgrid bump" list for v6 names
  (`_headerScrollContainer`, `_viewportScrollContainerY`, `scrollToX` header transform,
  `_handleScroll` threshold, `alwaysRenderColumn`). Drop P182 stage 2 text.

### D3 Options parity

- Both Studio grids: remove `frozenColumn: 0`; add `scrollRenderThrottling: 10` (v5 default, F6;
  keeps the far-jump behaviour budgets.spec.ts and debugHooks.ts:137 describe). Keep
  `forceSyncScrolling: false`, `enableMouseWheelScrollHandler: false`, `enableColumnReorder: false`.
  Rewrite the `enableColumnReorder` comments (SlickGridHost.vue:2079-2081,
  ConsoleSlickGrid.vue:693): v6 has native drag, no Sortable; still off because columns reorder
  through ColumnsMenu.vue.
- CommitGrid (packages/git-ui): remove `rowTopOffsetRenderType` (:879, already `transform`, now the
  only mode); add `scrollRenderThrottling: 10` (v5 default it ran on); rewrite the comments that
  cite SortableJS (:873) and v5 internals (`e.which === keyCode.PAGE_DOWN`, :573-578: re-read v6
  `handleKeyDown` and restate with `e.key`; the PageUp/PageDown claim must still hold or the comment
  and gridKeyboard behaviour get fixed); the tabindex sweep comment (:887-914) counts v5's six panes
  and four viewports: re-count on v6 DOM, keep the sweep.
- `mixinDefaults`: leave default false (F10) unless the C4 audit finds a host comparing or mutating
  its own column objects after `setColumns`; then fix the caller to use `getColumns()`/
  `updateColumnById`, not `mixinDefaults: true`.

### D4 Host code (single canvas)

SlickGridHost.vue and ConsoleSlickGrid.vue:
- `viewportEl = grid.getViewports()[1] ?? ...` (:2174, :748) to `grid.getViewportNode()`.
- `tagRenderedRows`: drop the `.closest('.grid-canvas-right')` gate (:849, :321): every row node
  gets its testid now (one node per row, F1). Rewrite the F4 clone comment.
- Selectors `.grid-canvas-right ...` (:1048, :2202) to `.grid-canvas ...`.
- `headerRowEls` (:743-772, :2170-2172): one header now; keep the array type (`useEventListener`
  takes one element too) or narrow to one element, and fix the "both panes" comments.
- Context menu (F11): move `e.preventDefault()` below the `if (!hit) return` in both
  `onGridContextMenu` (SlickGridHost.vue:1772, ConsoleSlickGrid.vue:555) so an empty-canvas
  right-click behaves as in v5 (no handler ran there).
- F2 (F11): see Q2. Default keeps it; nothing to code.
- Comments citing `.slick-pane` (:750), `frozenColumn` (selection.ts:23, slickTheme.css), "frozen
  gutter" (kiraSlickGrid.ts:654-659, scrollVelocity.ts:51): rewrite.

### D5 CSS

`apps/kira-space/frontend/src/studio/views/shared/slick/slickTheme.css`:
- Every `.ui-state-default` selector (13) to `.slick-state-default`. Re-check each override still
  outranks v6 `slick.grid.css` (import order unchanged; v6 adds `!important` on
  `box-sizing: content-box` and `border-left/top/bottom: 0` of header columns: the app's own header
  cell `border-right` is unaffected; if `content-box` changes header geometry against `--kira-header-
  row-height`, size it through `height`/`line-height` already set, do not add `!important` wars
  beyond one documented rule).
- Delete P182 stage 2 rules (:215-246: `.kira-scroll-body`, `.grid-canvas-left` sticky,
  `.slick-pane-*` hide/widen, `margin-left: var(--sg-pin-w)`, corner z-index). Add D1b rules.
- `.kira-scroll-pane` (:107-112) now targets `.slick-content-root` (v6 writes inline `top` and
  `height` there in `resizeCanvas`); `.kira-scroll-viewport` height rule stays.
- Header rules (:95-106) per D1a.
- Rewrite the long P16/P182 comment at :14-44 to the single-viewport fact (both scrollers it
  describes are gone); keep `overscroll-none`.
- Row hover, selection, editor, insert rules: unchanged; confirm `.slick-row` now carries
  `.slick-widget-content` (not `.ui-widget-content`) if any rule keys on it (none in slickTheme.css
  today).

`packages/git-ui/src/theme/git.css`:
- `.kira-commit-grid .slick-pane` (:36) to `.kira-commit-grid .slick-content-root` (same intent:
  absolute, clipped, full width; independent of the Studio CSS import).
- `.slick-row.ui-widget-content` (:59) to `.slick-row.slick-widget-content`.

### D6 CommitGrid aria (F11)

CommitGrid writes `aria-rowcount` (:704), `aria-rowindex` (:736), `aria-colindex` (:764) itself;
v6 now writes the same attributes. Read v6's writers (grep `aria-rowindex`/`aria-rowcount` in
v6 source) and the call order against `onRendered`. If v6's values equal the app's for this grid
(no header shown: `showColumnHeader: false`), delete the app's duplicate writes. If they differ
(v6 counts the add-new row or header rows), keep the app's writes as the authority and make sure
they run after v6's on every path that writes (render and `updateRowCount`); graph-blank-rows.spec.ts
asserts `aria-rowcount` exactly. Studio grids: v6 aria attributes are additive; no app writer.

## 3. Owner-visible changes

With the defaults below: none intended in layout or scrolling. Listed residue:
- F2 opens the cell editor in the data grid (v6 default; keyboard Enter and double-click unchanged).
  Q2.
- Screen-reader output: Studio grids gain v6 `aria-rowindex`/`aria-colindex`/`aria-selected`.
- P182's accepted residues (range-drag autoscroll edges) may shift by the gutter width; tests in
  slick-grid.spec.ts keep the click/keyboard contract.

## 4. File ownership

One sequential Sonnet implementer. The work is order-dependent (subclass, then CSS, then hosts,
then tests against the result); no streams.

- `package.json`, `packages/git-ui/package.json`, `bun.lock`
- `apps/kira-space/frontend/src/studio/views/shared/slick/{kiraSlickGrid.ts, slickTheme.css,
  gridHostShared.ts, selection.ts, scrollVelocity.ts}`
- `apps/kira-space/frontend/src/studio/views/grid/SlickGridHost.vue`
- `apps/kira-space/frontend/src/studio/views/console/ConsoleSlickGrid.vue`
- `apps/kira-space/frontend/src/studio/debugHooks.ts` (comment)
- `packages/git-ui/src/components/CommitGrid.vue`, `packages/git-ui/src/theme/git.css`
- `packages/workbench/src/testing/ui/memProbe.ts` (`.slick-pane-top.slick-pane-right` count, :151,
  to `.kira-sg`)
- Tests (C4): `apps/kira-space/tests/ui/studio/support/{grid.ts, proof.ts, measure.ts}`,
  `tests/ui/studio/{slick-grid, console, tooltips, budgets}.spec.ts`,
  `tests/perf/studio/console-grid-scroll.spec.ts`,
  `tests/e2e-real/{sqlite,postgres,mariadb}-real.spec.ts`, plus every other hit of the C4 grep.
- Docs: `docs/ARCHITECTURE.md` (:132 version and facts, :144-145), `docs/v0.3.29/SPEC.md` Result.

## 5. Commit sequence

Fast checks (typecheck, lint, build) per commit. Conventional Commits, `!` not needed (no public
API).

- C1 `chore(deps)!`-free bump: `slickgrid` 6.0.0 in root and `packages/git-ui` `package.json`,
  `bun install`; confirm `sortablejs` left `bun.lock` and `bun run typecheck` reports only the
  expected v6 breakages. Do not commit a red tree: C1 lands together with C2 if typecheck fails
  without the subclass rewrite (one commit `feat(grid): slickgrid 6 ...`), else on its own.
- C2 Subclass and Studio CSS (D1a, D1b, D2, D5 Studio part). Gate before going on: build
  (`bun run build:test`), then run slick-grid.spec.ts's four P182 tests (lockstep on `scrollTop`
  write, gutter pinned and hit-testable at `scrollLeft = 300`, keyboard past right edge keeps
  active cell clear of gutter, gutter click while scrolled) in WebKit with selectors updated just
  for these four. Fail: stop, write the failure (which assertion, computed styles) to
  `docs/v0.3.29/plans/P801-part2-gate.md`, commit it, report back (Q1). Do not switch to D1d.
- C3 Hosts (D3 Studio part, D4) and the teardown listener check (D2).
- C4 Tests: `rtk bypass grep -rnE "grid-canvas-(right|left)|slick-viewport-right|slick-pane|
  frozenColumn|ui-state-|ui-widget|kira-scroll-body|kira-sticky-gutter|getViewports\(\)\[1\]|
  rowTopOffsetRenderType|style\.top" apps packages scripts` must end with zero hits outside comments
  that state v6 facts. Rewrite row-clone helpers: `RIGHT_PANE` scope in support/grid.ts goes away
  (one row node; `[data-testid="grid-row"][data-row=N]` now contains the gutter cell too, so any
  helper counting `.slick-cell` per row or indexing cells by position shifts by one: audit
  `nth`/`:nth-child`/`.slick-cell` index use); `GRID_SCROLLER_SELECTOR` and proof.ts:224 to
  `.slick-viewport`; slick-grid.spec.ts :374, :384, :508, :1333-1378 to single-canvas queries
  (gutter cell found inside the same row node; "gutter right edge" from the gutter cell box, not
  `.grid-canvas-left`); console.spec.ts :434 comment and `gutterAt` (same row now);
  console-grid-scroll.spec.ts :98; e2e-real three specs :95-98 (comment plus selector).
  Git graph specs use `.slick-viewport-top.slick-viewport-left`, which v6 keeps: no change unless
  they fail. F11 aria audit for CommitGrid (D6) lands here with graph-blank-rows.spec.ts green.
  Also D3 CommitGrid part and git.css (D5).
  `mixinDefaults` audit (D3): grep hosts for column-object identity/mutation after `setColumns`.
- C5 Perf check (section 7), result into SPEC Result. Fixes it forces land as their own commit.
- C6 Docs: ARCHITECTURE.md grid facts (version 6.0.0; plain mode, no pinning and why; per-row
  sticky gutter with `alwaysRenderColumn`; header in viewport with transform neutralized;
  `scrollRenderThrottling: 10`; 20 px horizontal render override). Prune stale v5 wording
  (frozen panes, row clones) wherever grep finds it in docs outside `docs/history/`.
- C7 Fixes from the targeted test runs (follow-up commits, per testing rules).

## 6. Tests

- Flow (Go) half: not applicable. Nothing crosses the IPC boundary; the bridge, wire and backend
  are untouched. The UI half is the existing grid suites, kept as the acceptance contract.
- UI specs, run by the implementer (WebKit, `--project=ui`, after `bun run build:test`):
  `studio/slick-grid.spec.ts`, `studio/console.spec.ts`, `studio/data-view.spec.ts`,
  `studio/interaction.spec.ts`, `studio/cell-editor.spec.ts`, `studio/grid-copy-menu.spec.ts`,
  `studio/mutations.spec.ts`, `studio/mask-preview.spec.ts`, `studio/tooltips.spec.ts`,
  `studio/console-large-result.spec.ts` (non-timing tests), `studio/scroll-trace.spec.ts`,
  `studio/proof-grid-lines.spec.ts`, `graph-blank-rows.spec.ts`, every `repo-graph-*.spec.ts`,
  `git-graph-plane.spec.ts`, `repo-commit-detail.spec.ts`; plus `ipc-frontend` mysql/clickhouse
  specs (they matched the grep). Unit: `tests/unit/studio/{kira-slick-grid, slick-selection,
  slick-data-source}.spec.ts` unchanged and green.
- New assertions, added to existing tests (no new spec file):
  - slick-grid.spec.ts P182 "pinned" test: after `scrollLeft = 300` and one frame, the first data
    column cell left of the gutter is under the gutter (elementFromPoint at the gutter centre hits
    the gutter) and the header corner cell left equals the viewport left within 1 px (D1b corner).
  - slick-grid.spec.ts: after `scrollLeft` += 600 (more than OVERSCAN_PX, less than 0.8 of the
    viewport width) and two frames, every header cell whose box intersects the viewport has a
    rendered body cell in the first visible row (guards the D2 `_handleScroll` override).
  - Teardown: post-destroy document `scroll` dispatch throws nothing (D2, F8).
- Visual (`visual` project, PR CI only): studio `data-view.spec.ts`, `console.spec.ts`,
  `proof-window.spec.ts`, `git-module.spec.ts`, `colour-band.spec.ts` render grids. Target zero
  pixel diff. Risk points: header height and padding (F9 `content-box!important`, `height:16px`
  stock rule), resize handle, gutter border at the sticky edge. Never `--update-snapshots`, locally
  or in this phase. A CI diff is read from the CI artifact: a regression is fixed in code; a diff
  the owner accepts as intended gets its baseline from the PR CI run's actual image, per the
  chapter's PR CI loop.
- ui-timing (PR CI, WebKit serial): the four title-matched groups in budgets.spec.ts, perf.spec.ts,
  slick-grid.spec.ts ("150ms sandbox gate"), console-large-result.spec.ts. Risk: F5 translateY rows,
  per-row sticky gutter, `alwaysRenderColumn` disabling v6's column lower-bound scan
  (`cleanUpAndRenderCells`: O(columns) per row per render). Implementer runs `--project=ui-timing`
  once locally near phase end for the slick-grid and budgets files; a failure is root-caused, not
  re-budgeted.
- `bun run test:ui` full suite is PR CI's; locally only the files above.

## 7. Perf checks (concrete questions only)

- PQ1: does D1 (per-row sticky gutter, translateY rows, `alwaysRenderColumn`) hold P182's gate?
  P182 acceptance: no fps drop beyond 2 in the sandbox probe at NCOLS=20 (stage 2 measured
  50.7 fps against 51.9). Run `NCOLS=20 bunx playwright test
  --config=apps/kira-space/playwright.perf.config.ts --project=perf grid-scroll` three times on the
  base commit `8ccdbd834` (v5, worktree checkout at that sha, `bun run build:test` first) and three
  times on C4's tip, same machine, same load (`uptime` load1 under 1.0 before each run). Compare
  medians. Gate: after >= before - 2 fps. Fail: stop and report (Q1), same as C2's gate.
- PQ2: horizontal-scroll lag of header and gutter has no sandbox probe (grid-scroll is vertical
  only). Same as P182: owner real-Mac check, listed in Result as user-run acceptance (Q3). No new
  probe code.
- No perf run for CommitGrid: its rows were already `transform`-positioned and its options keep v5
  defaults (D3); no concrete question.

## 8. License

slickgrid 6.0.0: MIT (`package.json` `license`, `LICENSE` file, copyright Leibman/McIntyre). No
runtime dependencies (was `sortablejs` MIT). No feature gated by tier: pinning, sticky and the
native drag code all ship in the same MIT package. Record in Result.

## 9. Owner questions (defaults apply unless the owner answers otherwise)

- Q1 Gutter mechanism. Default: D1 plain grid with per-row sticky gutter (native scroll on both
  axes, UX identical). If C2's WebKit gate or PQ1 fails, the implementer stops and reports; the
  alternative is D1d, v6 pinning: horizontal scroll becomes JS-driven with its own scrollbar below
  the grid body and a custom horizontal wheel forwarder. Owner picks then; no default switch.
- Q2 F2 in the data grid opens the active cell's editor (new v6 behaviour, same veto rules as
  Enter). Default: keep. Alternative: swallow F2 in `onKeydown` for identical behaviour.
- Q3 Real-Mac check after merge: header and gutter stay locked to the data during a horizontal and
  a diagonal trackpad fling in the data tab and console grid. Default: owner runs it as P182's
  user-run acceptance; any lag becomes its own follow-up phase.

## 10. Done when

- `slickgrid` 6.0.0 in both manifests, `bun.lock` without `sortablejs`, typecheck/lint/build clean,
  pre-commit hook green on every commit.
- C4's grep returns zero stale v5 hits; no `getViewports()[1]`, no `.grid-canvas-right` anywhere.
- KiraSlickGrid holds no v5-only member (`frozenColumn`, `canvasWidthL/R`, `_canvasTopL/R`,
  `setPaneFrozenClasses`, `bindAncestorScrollEvents`).
- Section 6 specs green locally; PQ1 within gate with numbers in Result.
- ARCHITECTURE.md states v6 facts; SPEC Result lists license, perf numbers, owner-visible residue
  (section 3), Q1-Q3 status, and any v6 patch version taken.
