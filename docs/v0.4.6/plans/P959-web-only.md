# P959: web-only fates

Tests tagged with Playwright's `tag: '@web'`, and why only a browser can run them. Paths are under
`apps/kira-space/tests/ui/`. An untagged test that calls a web-only helper throws on GPUI and sits on
the pending list; `P959-gpui-gaps.md` lists those.

## ADE (`ade-v2-*.spec.ts`)

| File | Test | Reason |
|---|---|---|
| last-said-layout | the Main tab box is two lines… | line clamp and `line-height` are CSS layout |
| last-said-layout | the plan card clamps at two lines… | same |
| notes | short notes show in full…; entries sit close | DOM overflow and spacing probes |
| plan | weekend bands carry the hatched pattern | `background-image` gradient |
| plan | a card shows its step, progress, span and a one-line title… | `text-overflow`, `white-space` |
| plan | a card is a 6px rounded box… | radius, border widths, root colour variable |
| plan | the task open in the panel is marked… | border widths, `outline-style` |
| plan | pressing a card shows no ring… | `:focus-visible`, `box-shadow`, `ring-*` class |
| plan | plan cards use colour only for the edge… | Tailwind colour classes |
| plan | branch tooltip shows plan colours | tooltip colour probes |
| plan | each day has a left bar… | bar radius and geometry |
| plan | the timeline has no date gutter… | scan of every DOM node's box |
| pr-glyph | the pending dot pulses… | CSS animation, `prefers-reduced-motion` |
| proof-chain | the markdown step draws at full height | rendered SVG size, `overflow` |
| proof-chain | summary and step text select | browser text selection |
| retention | leaving ADE collects the shell… | CDP DOM node counts |
| shell-bar | at 1440px the top bar is one grid line | CSS grid, root variable height |
| task-panel | Main tab rows share one grid | `min-height` |
| task-row | a task card has a 1px edge in its colour… | border widths, `--band` variable, `outline-style` |
| task-row | plan rows keep fixed columns… | `keyGeometry` helper is web only, `text-overflow` |
| task-step | a long step is cut to 20 characters… | `max-w-[20ch]` class |
| task-title-line | a long task title stays inside the colour band… | sets `--kira-font-size` on the root |

## Shell, settings, terminal, automations

| Test (`apps/kira-space/tests/ui/`) | Reason |
|---|---|
| `agent-usage`: the readout uses the interface font like the rest of the bar | Claim is a computed font family |
| `approvals-alignment`: every Studio kind lines up; task requests line up | Text baseline probe inserts DOM nodes; font variant and Monaco layer styles |
| `approvals-payload`: the two Monaco load tests | `MonacoEnvironment` global of the web editor |
| `automations-mcp`: an agent run's log text selects | CSS `user-select` and native drag selection |
| `capture`: title focused and selected on open; pushed item refocuses | DOM input selection range and `blur` |
| `consistency`: reduced motion | CSS animation duration under `prefers-reduced-motion` |
| `copy-icon-button`: a rejected clipboard write | Replaces `navigator.clipboard.writeText` |
| `docker-logs-copy`: live follow keeps the newest 20000 lines | DOM range selection and `DataTransfer` |
| `focus-ring`: rings never animate | Web Animations API |
| `network-offline`: a raw mutation runs after the window goes offline | Browser `offline` event |
| `operations`: Copy details and Copy error; hovering a row shows Copy command | Claim is the history of clipboard writes |
| `panel-resize`: a release the splitter never sees | DOM event suppression |
| `resize-handle-color`: line handle, Monaco sash, SlickGrid column handle | `box-shadow`, CSS variable, `::after` |
| `selection-colour`: text selection grey; keyboard-focused switch ring | `::selection`, `outline-*` |
| `shortcut-hints`: the whole Linux UA group | Overrides `navigator.userAgent` |
| `shortcut-hints`: the two right-aligned chord tests | CSS `padding-right` of the menu item |
| `terminal-links`: resizes that keep the grid | Injects CSS on the terminal host |
| `terminal-paste`: native paste with ESC | Synthetic `ClipboardEvent` with `DataTransfer` |
| `ui-leftovers`: default cursor; KeyValue right-click; tooltip above TextPromptDialog | CSS `cursor`, `MutationObserver`, `z-index` |
| `window-chrome`: title right after window controls; metrics sample tooltip | CSS custom property and padding; token colour probe |

## Git workspace and graph

| Test | Reason |
|---|---|
| `repo-floating-geometry` 'a tooltip flips above a trigger with no room below' | injects a DOM button |
| `repo-graph-columns` 'the grid has the four columns … widest rendering' | measures text in a canvas |
| `repo-graph-columns` 'Git graph font size scales grid text and row height' | reads `font-size` |
| `repo-graph-columns` 'every cell shows a pointer cursor …' | reads `cursor` |
| `repo-graph-columns` 'a second chunk at the same lane count keeps the header columns' | marks DOM nodes to prove no rebuild |
| `repo-graph-stream-lanes` 'rows never render without their lanes …' | `MutationObserver` over added nodes |
| `repo-graph-lines`, both tests | samples screenshot pixels |
| `repo-graph-paging`, all four tests | reads SVG circle and path geometry |
| `repo-commit-meta` 'Show more reveals … the pane scrolls' | reads `overflow-y` |
| `repo-file-tree` 'the status letter is smaller than its row' | reads `font-size` |
| `repo-workspace` 'the Git panel top-level tabs render at 4px radius …' | reads `border-radius`, `letter-spacing` |
| `repo-file-tree` 'a double click event opens a pinned diff tab' | synthetic `dblclick` |
| `repo-graph-change-request-index` 'a quick blur and focus sends one sync request' | DOM window events |
| `repo-graph-branch-order` 'sibling branches that interleave …' | reads SVG path data |
| `repo-graph-keep-state`, six tests that tag a node | tag DOM nodes to prove they stay mounted |
| `repo-config-file`, `repo-config-form`, the test calling `expectHighlighted` | token colours through `webLocator` |

## Studio: API, approvals by MCP, proof, streams

### api-field-caret.spec.ts

- native control owns glyphs and caret (per kind): caret position and which element paints glyphs (`selectionStart`, computed style).
- grpc-target and grpc-metadata-value: native control owns glyphs and caret: same.
- multi-line cell keeps native Up/Down; one-line cell still steps rows: native textarea caret movement.

### api-ui-consistency.spec.ts

- a disabled Call button dims via opacity, not an unreadable label (D3): `opacity` is not a GPUI style read.
- the request body: a resolved {{variable}} has a colour of its own, hovers, and completes: editor token colour from computed style.
- the request body {{variable}} hover escapes the editor pane (G20 D7): CSS z-index and `position` of a DOM tooltip.
- a placeholder is muted text, and the elapsed caption is secondary text (D8/D9): `::placeholder` computed colour.

### control-sizing.spec.ts

- every test except `the role layer changes no rendered control height` and `the first document tab sits vertically centred`: box-shadow focus ring, outline, radius, font size and CSS custom properties: none is a GPUI style read.

### dbmcp-approval.spec.ts

- a long statement scrolls the body, wraps, and shows the divider only while more is below: `webLocator` helpers read the editor scroller.
- the statement is syntax highlighted: token classes of the web editor.

### proof-grid-lines.spec.ts

- all three tests: `::after` borders, custom-property colour probe, class `kira-grid--lined`.

### proof-image.spec.ts

- all three tests: `naturalWidth`/`naturalHeight`, `src`/`alt`, JPEG bytes on the browser clipboard.

### proof-markdown.spec.ts

- table step, pie, flowchart and sequence, drawn svg holds no script: DOM of the Mermaid svg.
- a remote image node is never fetched: `page.route`.
- markdown holding HTML draws it as literal text: absence of DOM elements.
- the copied screenshot holds the markdown: browser clipboard image.

### proof-window.spec.ts

- the explanation and summary show in full at the larger size: `text-overflow`, font size.
- tabs follow step order and the data renders literally: absence of a DOM element.
- a long key-value value shows in full: fit of a `.cell`.
- proof text selects; proof document text selects: `window.getSelection`.
- a restored result scroll renders at rest: scroll trace (`__kiraScrollTrace`).
- the copied screenshot matches the screen; includes an open cell editor: browser clipboard image and `devicePixelRatio`.
- save screenshots writes every tab; the menu shows and changes the save location: evaluate over the save flow (clipboard, block layout).

### sqs-poll-visibility.spec.ts

- opening the tab and moving window focus never polls: dispatches browser `blur`/`focus` on `window`.

## Studio: grid, budgets, tooltips

| Spec (`studio/`) | Tests | Why only a browser can run it |
|---|---|---|
| `budgets.spec.ts` | interaction budgets | Wall-clock frame timing and mutation observers |
| `perf.spec.ts` | perf tripwires | Frame timing from `requestAnimationFrame`, DOM cell count, app globals |
| `slick-grid-layers.spec.ts` | both | CDP layer tree and restyle trace |
| `slick-grid.spec.ts` | spike exit criteria; teardown with a catch-up render; listener net | Style tags, retention globals, mutation counts, patched `addEventListener` |
| `slick-grid.spec.ts` | catch-up pacing; runway onset; pacing with insert rows | Scroll trace global and frame pacing |
| `slick-grid.spec.ts` | scroll event after teardown | Dispatches DOM scroll events |
| `slick-grid.spec.ts` | both 150ms select-all gates | Wall-clock time of a synchronous DOM click |
| `slick-grid.spec.ts` | gutter and header move in the same task; fast vertical scroll | Reads layout in the same task or frame as a scroll write |
| `slick-grid.spec.ts` | column min-width and overscroll | `overscroll-behavior` is a CSS scroll property |
| `slick-grid.spec.ts` | column-resize drag keeps the grid | Claims DOM node identity through a stamped attribute |
| `tooltips.spec.ts` | flips below; shifts back on-screen | Injects a DOM trigger and dispatches a pointer event |

## Studio: approvals, settings, shell

| File | Test | Why |
|---|---|---|
| approvals-exec-layout | the raw command toggle is sentence case at the value edge | reads `text-transform` |
| approvals-sections | an opened stored row puts its field in the same column | reads `display` |
| autocomplete | the FILTER label lights up, an idle blur is a no-op | `blur`, class colour state |
| autocomplete | Copy document surfaces a rejected clipboard write | replaces the browser clipboard |
| autocomplete | both popups render in the same data font | reads `font-family` |
| consistency-docker-automations | docker origin icons are codicons, not lucide svgs | asserts the web icon library |
| e2e-kept-expiry | the retention setting is sent as the recorded patch | `blur` |
| font-roles | data surfaces render in the data font | reads `font-family` |
| font-roles | chrome renders in the interface font | reads `font-family`, root CSS variable |
| leaks | tab/store symmetry, connection delete purges the tree | reads JS retention hooks of the web app |
| mode-switch | a mode tab's icon renders at its own design size | screenshot pixel read |
| scroll-trace | `__kiraScrollTrace` inert until start | web-only scroll trace hook |
| tab-switch-retention | a gRPC tab keeps its schema after six minutes away | `clock.setFixedTime` |
| tabs | the tab strip scrolls once tabs overflow it | reads `overflow-x` |
| ui-leftovers-docker-automations | ANSI colour renders as styled spans | reads the `style` attribute |
| ui-leftovers-docker-automations | the run log keeps ANSI colour | reads the `style` attribute |
| workbench | inset from the window edge | reads `padding` |
| workbench | scrollbar corner is not opaque white | WebKit pseudo-element |
