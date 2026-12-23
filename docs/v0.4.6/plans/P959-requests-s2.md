# P959 step 2, stream 2: requests

One line per request. Specs are under `apps/kira-space/tests/ui/`. Until a request lands, the listed lines keep their
browser code, so the neutral typecheck and N28 fail on exactly those.

- fixtures: export `inMockPage` and `addMockScript` from `tests/ui/fixtures.ts` (a spec may not import `driver/`). Used to inject a fake browser event or global, all in `@web` or browser-only set-up: `network-offline` 14, `panel-resize` 90, `prompts-typing` 23, `shortcut-hints` 68 (`addInitScript`), `focus-ring` 42 (blur), `copy-icon-button` 40 (`writeText` stub), `docker-logs-copy` 43 to 66 (range selection, `setData` spy), `terminal-paste` 17 (synthetic paste), `terminal-links` 31 and 42 (style the host), `approvals-payload` 63 (`MonacoEnvironment`).
- helper `textColours(locator): Promise<string[]>` (own, `.codicon` and every text-bearing descendant's colour): `agent-usage` 93.
- helper `textBaseline(locator): Promise<number>` (first text line's alphabetic baseline; browser code now in the spec): `approvals-alignment` 31.
- helper `opaqueLayers(locator): Promise<string[]>` (editor root and `.monaco-editor-background`, `class=background`) and part `editor-margin-area` (`.margin`): `approvals-alignment` 539, 548.
- helper `selectionRange(locator): Promise<[number, number]>` for an input: `capture` 122, 146; also `locator.blur()` for 140 once tagged (done, `@web`).
- helper `focusedSample(locator)` (outline colour, `:focus-visible`, outline transitions, running animation count) and `focusedTestId(page)`: `focus-ring` 24, 43, 44, 62.
- helper `tokenStyle(page, property, value): Promise<string>` (computed value of a `var(--kira-*)` on a probe node): `focus-ring` 6, `ui-leftovers` 669, `window-chrome` 211.
- helper `pseudoStyle(locator, '::after' | '::selection', property)`: `resize-handle-color` 122, `selection-colour` 57.
- helper `textPoint(locator, needle): Promise<{ x, y }>` (middle of the first occurrence, relative to the locator; GPUI can use text runs): `terminal-file-links` 71.
- helper `editorCursor(locator): Promise<{ line, col } | null>`: `terminal-file-links` 375.
- helper: move `gridProblems`, `snapshot` and `selectedSubject` of `graph-blank-rows` (77, 127, 178) into a support file; box geometry and `scroll` can express them on GPUI. Its `VIEWPORT` should become `part('grid-viewport-top')`.
- helper `selectionSnapshot` or a flag: `ui-leftovers` 506 and 524 (`MutationObserver` records `aria-selected` when the menu appears).
- helper `insideAt(page, x, y, testid): Promise<boolean>` (`elementFromPoint`; GPUI has `hit`): `toast-placement` 154.
- part `icon` family, web `.codicon-<name>`: `play` (`color-rails` 257), `trash` (`consistency-git` 175), `copy` and `check` (`copy-icon-button` 55 to 67), `run-all` (`running-ops-status` 41, 44), `robot` (`status-agents` 61), `dashboard` (`agent-usage` 209), any (`consistency` 249, 324 `.animate-spin`, 378 by name). One helper `codicon(name)` covers all.
- part `find-widget-open` (`.find-widget.visible`): `consistency` 106.
- part `error-tone` (`.text-error`): `consistency` 253.
- part `editor-token` (`span[class^="mtk"]`): `operations-db` 388.
- part `workbench-highlight` (`[data-slot="highlighted-text"] mark`): `ui-leftovers` 638.
- part `tooltip-svg` or the icon part (`[data-slot="tooltip-content"] svg`): `window-chrome` 221.

Not blocking typecheck or N28, but these fail on GPUI until the mark or driver offers a neutral form:

- active mode tab: `toHaveClass(/is-active/)` in `modules`, `automations-module`, `automations-scripts`. A `data-active` on `ModeSwitcher` would express it.
- `data-state`, `aria-pressed`, `tabindex` assertions and `selectOption` (`host-offline`, `agent-provider`).
- pending grid cell: `toHaveClass(/pending-edit/)` in `ui-leftovers`.
