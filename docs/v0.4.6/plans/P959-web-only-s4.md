# P959 stream 4: web-only fates

Each is tagged `@web`; reason is why GPUI cannot hold the claim. Paths under `apps/kira-space/tests/ui/studio/`.

## api-field-caret.spec.ts

- native control owns glyphs and caret (per kind): caret position and which element paints glyphs (`selectionStart`, computed style).
- grpc-target and grpc-metadata-value: native control owns glyphs and caret: same.
- multi-line cell keeps native Up/Down; one-line cell still steps rows: native textarea caret movement.

## api-ui-consistency.spec.ts

- a disabled Call button dims via opacity, not an unreadable label (D3): `opacity` is not a GPUI style read.
- the request body: a resolved {{variable}} has a colour of its own, hovers, and completes: editor token colour from computed style.
- the request body {{variable}} hover escapes the editor pane (G20 D7): CSS z-index and `position` of a DOM tooltip.
- a placeholder is muted text, and the elapsed caption is secondary text (D8/D9): `::placeholder` computed colour.

## control-sizing.spec.ts

- every test except `the role layer changes no rendered control height` and `the first document tab sits vertically centred`: box-shadow focus ring, outline, radius, font size and CSS custom properties: none is a GPUI style read.

## dbmcp-approval.spec.ts

- a long statement scrolls the body, wraps, and shows the divider only while more is below: `webLocator` helpers read the editor scroller.
- the statement is syntax highlighted: token classes of the web editor.

## proof-grid-lines.spec.ts

- all three tests: `::after` borders, custom-property colour probe, class `kira-grid--lined`.

## proof-image.spec.ts

- all three tests: `naturalWidth`/`naturalHeight`, `src`/`alt`, JPEG bytes on the browser clipboard.

## proof-markdown.spec.ts

- table step, pie, flowchart and sequence, drawn svg holds no script: DOM of the Mermaid svg.
- a remote image node is never fetched: `page.route`.
- markdown holding HTML draws it as literal text: absence of DOM elements.
- the copied screenshot holds the markdown: browser clipboard image.

## proof-window.spec.ts

- the explanation and summary show in full at the larger size: `text-overflow`, font size.
- tabs follow step order and the data renders literally: absence of a DOM element.
- a long key-value value shows in full: fit of a `.cell`.
- proof text selects; proof document text selects: `window.getSelection`.
- a restored result scroll renders at rest: scroll trace (`__kiraScrollTrace`).
- the copied screenshot matches the screen; includes an open cell editor: browser clipboard image and `devicePixelRatio`.
- save screenshots writes every tab; the menu shows and changes the save location: evaluate over the save flow (clipboard, block layout).

## sqs-poll-visibility.spec.ts

- opening the tab and moving window focus never polls: dispatches browser `blur`/`focus` on `window`.

## Codemod-listed

- api-ui-consistency placeholder test (D8/D9): `@web`, listed above.

## Untagged, still reach the DOM through a helper (fate needs the helper, see P959-requests-s4.md)

- api-variables-form, connection-files, connection-form tests calling `expectHighlighted`: keep on GPUI once the helper reads GPUI text runs.
- api-lifecycle, api-order: `isMacUserAgent` (webOnly helper, answers on both drivers): neutral.
