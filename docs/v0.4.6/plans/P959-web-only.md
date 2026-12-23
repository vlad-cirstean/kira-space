# P959: web-only fates

Tests tagged with Playwright's `tag: '@web'`, and why only a browser can run them. Paths are under
`apps/kira-space/tests/ui/`. An untagged test that calls a web-only helper throws on GPUI and sits on
the pending list; `P959-gpui-gaps.md` lists those.

## ADE (`ade-v2-*.spec.ts`)

| File | Test | Reason |
|---|---|---|
| last-said-layout | the Main tab box is two lines… | line clamp and `line-height` are CSS layout |
| last-said-layout | the plan card clamps at two lines… | same |
| last-said | the reply is phrasing content… | checks DOM element kinds |
| notes | a note entry is padded 6px | `padding-top` |
| plan | weekend bands carry the hatched pattern | `background-image` gradient |
| plan | a long card title is cut to one line… | `text-overflow`, `white-space` |
| plan | a card is a 6px rounded box… | radius, border widths, root colour variable |
| plan | the open task is framed by its border colour alone… | border widths, `outline-style` |
| plan | pressing a card shows no ring… | `:focus-visible`, `box-shadow`, `ring-*` class |
| plan | plan cards use colour only for the edge… | Tailwind colour classes |
| plan | the branch tooltip list rows sit 2px apart | `row-gap` |
| plan | a day's left bar has rounded ends | radius |
| plan | no element draws a date gutter | scan of every DOM node's box |
| pr-glyph | the pending dot pulses… | CSS animation, `prefers-reduced-motion` |
| proof-chain | the markdown step does not hide its overflow | `overflow` |
| proof-chain | summary and step text select | browser text selection |
| retention | leaving ADE collects the shell… | CDP DOM node counts |
| shell-bar | at 1440px the top bar is one grid line | CSS grid, root variable height |
| task-panel | a Main tab row is as tall as its minimum height | `min-height` |
| task-row | a task card has a 1px edge in its colour… | border widths, `--band` variable, `outline-style` |
| task-row | a plan head keeps its key whole beside the title, both lists | `keyGeometry` helper is web only, `text-overflow` |
| task-step | a long step is cut to 20 characters… | `max-w-[20ch]` class |
| task-title-line | a long task title stays inside the colour band… | sets `--kira-font-size` on the root |

## Shell, settings, terminal, automations

| Test (`apps/kira-space/tests/ui/`) | Reason |
|---|---|
| `agent-usage`: the readout uses the interface font like the rest of the bar | Claim is a computed font family |
| `approvals-alignment`: every Studio kind lines up; task requests line up | Text baseline probe inserts DOM nodes; font variant and Monaco layer styles |
| `approvals-payload`: the two Monaco load tests | `MonacoEnvironment` global of the web editor |
| `automations-mcp`: an agent run's log text selects | CSS `user-select` and native drag selection |
| `capture`: the selection covers the whole title, on open and of a pushed item | DOM input selection range |
| `consistency`: reduced motion | CSS animation duration under `prefers-reduced-motion` |
| `copy-icon-button`: a rejected clipboard write | Replaces `navigator.clipboard.writeText` |
| `docker-logs-copy`: live follow keeps the newest 20000 lines | DOM range selection and `DataTransfer` |
| `focus-ring`: rings never animate | Web Animations API |
| `network-offline`: a raw mutation runs after the window goes offline | Browser `offline` event |
| `operations`: each copy action writes the clipboard once | Claim is the history of clipboard writes |
| `panel-resize`: a release the splitter never sees | DOM event suppression |
| `resize-handle-color`: line handle, Monaco sash, SlickGrid column handle | `box-shadow`, CSS variable, `::after` |
| `selection-colour`: text selection grey; keyboard-focused switch ring | `::selection`, `outline-*` |
| `shortcut-hints`: the whole Linux UA group | Overrides `navigator.userAgent` |
| `shortcut-hints`: the two right-aligned chord tests | CSS `padding-right` of the menu item |
| `terminal-links`: resizes that keep the grid | Injects CSS on the terminal host |
| `terminal-paste`: native paste with ESC | Synthetic `ClipboardEvent` with `DataTransfer` |
| `ui-leftovers`: default cursor; KeyValue right-click; tooltip above TextPromptDialog | CSS `cursor`, `MutationObserver`, `z-index` |
| `window-chrome`: title inside the drag region; metrics readout font and tooltip ground | CSS custom property, padding, `font-family`, token colour probe |

## Git workspace and graph

| Test | Reason |
|---|---|
| `repo-floating-geometry` 'a tooltip flips above a trigger with no room below' | injects a DOM button |
| `repo-graph-columns` 'the date column fits its widest rendering' | measures text in a canvas |
| `repo-graph-columns` 'Git graph font size scales grid text' | reads `font-size` |
| `repo-graph-columns` 'every cell shows a pointer cursor' | reads `cursor` |
| `repo-graph-columns` 'a second chunk at the same lane count keeps the header columns' | marks DOM nodes to prove no rebuild |
| `repo-graph-stream-lanes` 'rows never render without their lanes …' | `MutationObserver` over added nodes |
| `repo-graph-lines`, both tests | samples screenshot pixels |
| `repo-graph-paging`, all four tests | reads SVG circle and path geometry |
| `repo-commit-meta` 'the expanded commit body sits in a pane that scrolls' | reads `overflow-y` |
| `repo-file-tree` 'the status letter is smaller than its row' | reads `font-size` |
| `repo-workspace` 'the Git panel top-level tabs render at 4px radius …' | reads `border-radius`, `letter-spacing` |
| `repo-file-tree` 'a double click event opens a pinned diff tab' | synthetic `dblclick` |
| `repo-graph-change-request-index` 'a quick blur and focus sends one sync request' | DOM window events |
| `repo-graph-branch-order` 'sibling branches that interleave …' | reads SVG path data |
| `repo-graph-keep-state` 'the kept graph and detail pane stay the same DOM nodes…' | tags DOM nodes |
| `repo-config-file` 'the file text is highlighted as YAML', `repo-config-form` 'the YAML tab stays highlighted…' | token colours through `webLocator` |

## Studio: API, approvals by MCP, proof, streams

### api-field-caret.spec.ts

- native control owns glyphs and caret (per kind): caret position and which element paints glyphs (`selectionStart`, computed style).
- grpc-target and grpc-metadata-value: native control owns glyphs and caret: same.
- multi-line cell keeps native Up/Down; one-line cell still steps rows: native textarea caret movement.

### api-ui-consistency.spec.ts

- a disabled Call button dims via opacity, not an unreadable label (D3): `opacity` is not a GPUI style read.
- the request body: a resolved {{variable}} has a colour of its own: editor token colour from computed style.
- the request body {{variable}} hover escapes the editor pane (G20 D7): CSS z-index and `position` of a DOM tooltip.
- a placeholder is muted text, and the elapsed caption is secondary text (D8/D9): `::placeholder` computed colour.

### control-sizing.spec.ts

- the control height variables, the focus rings, radius and type size tests: none is a GPUI style read. The height claims are untagged and compare literal pixels.

### dbmcp-approval.spec.ts

- a long statement wraps inside its editor: `webLocator` helpers read the editor scroller.
- the statement is syntax highlighted: token classes of the web editor.

### proof-grid-lines.spec.ts

- all three tests: `::after` borders, custom-property colour probe, class `kira-grid--lined`.

### proof-image.spec.ts

- all three tests: `naturalWidth`/`naturalHeight`, `src`/`alt`, JPEG bytes on the browser clipboard.

### proof-markdown.spec.ts

- contract: the drawn svg holds no script, image or outside link: DOM of the Mermaid svg.
- contract: a remote image node is never fetched: `page.route`.
- contract: the copied screenshot holds the markdown: browser clipboard image.

### proof-window.spec.ts

- the explanation and summary show in full at the larger size: `text-overflow`, font size.
- proof text selects; proof document text selects: `window.getSelection`.
- a restored result scroll renders at rest: scroll trace (`__kiraScrollTrace`).
- the copied screenshot matches the screen; includes an open cell editor: browser clipboard image and `devicePixelRatio`.
- save screenshots writes every tab; the menu shows and changes the save location: evaluate over the save flow (clipboard, block layout).

### sqs-poll-visibility.spec.ts

- moving window focus never polls: dispatches browser `blur`/`focus` on `window`.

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
| approvals-exec-layout | the raw command toggle is not upper-cased by style | reads `text-transform` |
| approvals-sections | an opened stored row is laid out as a grid | reads `display` |
| autocomplete | the FILTER label lights up once a filter applies | class colour state, `blur` |
| autocomplete | Copy document surfaces a rejected clipboard write | replaces the browser clipboard |
| autocomplete | both popups use the same data font | reads `font-family` |
| consistency-docker-automations | docker origin icons are codicons, not lucide svgs | asserts the web icon library |
| cell-editor | selecting another cell keeps the same editor | stamps a DOM node |
| http-request | a grow field wraps its textarea and overlay onto the same lines | reads wrapped line layout of the web overlay |
| font-roles | data surfaces render in the data font | reads `font-family` |
| font-roles | chrome renders in the interface font | reads `font-family`, root CSS variable |
| leaks | tab/store symmetry, connection delete purges the tree | reads JS retention hooks of the web app |
| mode-switch | a mode tab's icon renders at its own design size | screenshot pixel read |
| scroll-trace | `__kiraScrollTrace` inert until start | web-only scroll trace hook |
| tabs | the overflowing tab strip does not hide its overflow | reads `overflow-x` |
| workbench | inset from the window edge | reads `padding` |
| workbench | scrollbar corner is not opaque white | WebKit pseudo-element |
