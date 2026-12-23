# P959 stream 4: requests

Paths are under `apps/kira-space/tests/ui/studio/`. A spec keeps the old read until its request lands.

## Parts (`driver/parts.ts`: name, web selector)

- `side-empty`, `.side-empty`: api-ui-consistency.
- `url-field`, `.url-field`; `grpc-target-field`, `.grpc-target-field`; `highlight-overlay`, `.highlight-overlay`: api-ui-consistency, http-request (replaces its `xpath=..` wrapper: the field's box holding the overlay).
- `field-box`, `.p-input`: api-ui-consistency (`:has([data-testid="http-url"])`).
- `response-status-row`, `.response-status-row`; `response-body`, `.response-body`: api-ui-consistency, http-history, http-raw, http-request.
- `request-splitter`, `.request-splitter`: grpc-request, http-request.
- `text-match`, `mark`: collections, dbmcp-kept-params, docker-module.
- `method-label`, `.method`: collections.
- `icon`, `.codicon`; `icon-check`, `.codicon-check`; `icon-grpc`, `.codicon-symbol-interface`; `icon-markdown`, `.codicon-markdown`: docker-module, api-ui-consistency, grpc-request, proof-markdown.
- `kind-icon`, `svg.icon`: connections (its `width` attribute needs `toHaveCSS('width', ..)` or a `data-size`).
- `truncated-text`, `.truncate`: dbmcp-preview.
- `popover-text`, `pre`; `colorized-token`, `[data-colorized] span`: dbmcp-preview.
- `editor-token`, `span[class*="mtk"]`: dbmcp-approval.
- `grid-host`, `.slick-grid-host`; `record-cell`, `.cell`: proof-grid-lines, proof-window.
- `rich-bold`, `b`; `rich-image`, `img` (absence checks): proof-markdown, proof-window.
- `diagram-svg`, `svg`; `diagram-label`, `svg text`; `diagram-bar`, `svg g[class^="bar-plot"] rect`; `diagram-slice`, `svg path.pieCircle`: proof-markdown.

## Helpers (web by nature, over `webLocator`/`webPage`; the specs' tests are tagged `@web`)

- `caretAt(field)` and `setCaret(field, at)` (`selectionStart`): api-field-caret, http-request.
- `fieldOwnership(field)`, the object api-field-caret `ownership` reads today: api-field-caret.
- `rootLength(page, cssVar)`, control-sizing `rootVar` moved: control-sizing.
- `placeholderColour(field)`, `tokenColour(page, cssVar)`: api-ui-consistency, proof-grid-lines.
- `plainTokenColour(body)`, api-ui-consistency `readKeyColor` moved: api-ui-consistency.
- `tokenClassCount(tokens)`: dbmcp-approval.
- `hasTokenColour(view, rgb)`, moved from http-request-body: http-request-body.
- `menuLayoutProblems(items)`: docker-module (its test is untagged: tag it with the helper, or keep it on GPUI with a neutral box check).
- `domClick(locator)` (click with no scroll): grpc-request, http-request (same: tag with the helper).
- `measureGrowField(wrap)`, `charPoint(wrap, index)`: http-request.
- `pseudoStyle(row, '::after')`: proof-grid-lines.
- `imageSize(img)`: proof-image.
- `svgUnsafeCounts(root)`, `abortedRequests(page, glob)`: proof-markdown.
- `copiedImages(page)` (count and first bytes): proof-markdown, proof-window.
- `selectionText(page)`, `scrollTrace(page)`, `devicePixelRatio(page)`, `blockLayout(location)`: proof-window.
- `dropFocus(page)` (blur the active element, also on GPUI): s3-object-edit.
- `rootVarValue(page, name)` (GPUI: row height of the app): settings-apply-on-save.
- `cycleWindowFocus(page)`: sqs-poll-visibility.
- `expectHighlighted` neutral (read GPUI text runs, not `webLocator`): api-variables-form, connection-files, connection-form. Their tests stay untagged.

## Driver or app gaps (not residue; these throw or fail on GPUI today)

- `data-state` is read by api-agent-access, api-config-files, api-ui-consistency, api-variables-form, api-variables-matrix, connection-mask-review, connection-privacy, connections, docker-edit, docker-module, docker-restore, grpc-request, http-history, proof-stale, settings-apply-on-save. A mark needs the state: allow app-owned `data-state`, or add `data-*`/`aria-checked`.
- State attribute in place of a class (`toHaveClass`): `mode-tab` `aria-pressed` is not a mark attribute (grpc-request, http-history, http-request); status tone `ok`/`err`/`warn` (grpc-request, http-history, http-raw, http-request, dbmcp-approval, docker-module log line and engine CPU); `swatch-none` (api-ui-consistency); find toggle `is-active` (grpc-request).
- `type`, `readonly`, `placeholder`, `src`, `alt` are not mark attributes: secret-reveal, secrets, connection-explain-threshold, proof-image.
- `selectOption` (connection-privacy, docker-edit, http-request-body), `blur` (docker-edit, sqs-poll-visibility), `timezoneId` (proof-markdown, every test) throw on GPUI.
