# P959 step 2, stream 5: requests

Specs are under `apps/kira-space/tests/ui/studio/`. Sites listed here are the N28 and neutral typecheck hits left.

## Helpers

- `webOnly.ts` `webEval(target, fn, arg)` (`page.evaluate` or `locator.evaluate`), for `@web` tests only: `slick-grid.spec.ts`, `slick-grid-layers.spec.ts`, `budgets.spec.ts`, `perf.spec.ts`, `tooltips.spec.ts` (two injected-trigger tests). N28 does not flag the name.
- `webOnly.ts` `cdpSession(page)` plus a `CDPSession` type re-export: `slick-grid-layers.spec.ts` lines 1, 24, 99.
- `domClick(locator)`, a click that leaves focus where it is (web `el.click()`): `grid-commit-in-flight.spec.ts:131`.
- `pasteText(page, target, text)` (web dispatches a `ClipboardEvent` paste; elsewhere clipboard write and paste chord): `console-script.spec.ts:148`.
- `wordBox(view, word)` in `studio/support/editor.ts`, shared with `hoverWord`: `document-edit.spec.ts:108`.
- `stampNode(locator, attribute, value)`, a DOM identity mark: `cell-editor.spec.ts:597`.
- `inlineStyle(locator, property)`: `row-coloring.spec.ts:44`.
- `themeColor(page, token)`, the resolved colour of a CSS token: `data-view.spec.ts:910`.
- `expectEditorReadOnly(container)` (web `textarea.inputarea` has `readonly`): `cell-editor.spec.ts:890`.

## Parts

- `grid-focus`, web `.kira-sg > [tabindex="0"]`: `grid-clipboard-bytes`, `grid-copy-menu` (two), `grid-copy-truncated`, `mask-copy`, `slick-grid` (three).
- `grid-search-match`, web `.search-match`, and `grid-search-match-current`, web `.search-match-current`: `data-view.spec.ts` 907, 983, 1002.
- `grid-select-all-active`, web `.slick-grid-host.kira-select-all`: `slick-grid.spec.ts` (four).
- `grid-header-key-fk`, web `.header-key.is-fk`: `slick-grid.spec.ts` 945, 960.
- `native-datetime-input`, web `input[type="datetime-local"]` (claimed absent): `cell-editor.spec.ts:710`.
- `result-explain-icon`, web `.codicon-list-tree`: `console-explain.spec.ts:85`.
- `hue-icon-sky`, web `.text-hue-sky`: `view-head-band.spec.ts:50`.

## Driver and tools

- GPUI `toHaveClass` throws. These specs claim state classes with no state attribute on web or mark: `pending-edit`, `pending-delete`, `kira-cell-selected`, `cell-masked`, `has-indicator`, `is-active`. Map each token to a mark state in one table, so specs keep their bytes. Same for `getAttribute('class')` in `grid-commit-in-flight.spec.ts`.
- GPUI marks have no `aria-pressed`: `console`, `data-view`, `mask-copy`, `mask-preview` assert it.
- `style()` cannot read `box-shadow` on GPUI: `cell-editor.spec.ts` (splitter), `view-head-band.spec.ts`.
- `tooltips.spec.ts` "app-owned surface" reads `aria-describedby` and locates `#id`; GPUI has neither.
- `compare.ts` reports a title that gains ` @web` as a lost test. Strip the tag before matching titles.
