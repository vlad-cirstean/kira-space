# P968: web-only tests, unit specs, perf subjects

Tables for `P968.md` 5.3, 5.6 and 6.2. Reasons why each `@web` test needs a browser:
`P959-web-only.md`. Nothing here removes anything.

## 1. `@web` tests (5.3)

158 tests: bench 8, browser 17, covered 18, ported 104, rust 11. Counted per test, including tests inside tagged `describe` blocks.

Verdicts:

- `covered`: named GPUI test asserts the same claim.
- `rust`: named crate test holds it.
- `bench`: `kira-bench` subject and limit (`apps/kira-space-gpui/bench/limits.json`).
- `port`: claim matters and nothing holds it. Goes to P966 and blocks the gate. A claim the owner
  chooses to drop instead needs the owner's word.
- `browser`: GPUI cannot have the defect.
- `ported`: was `port`; the named test now runs on GPUI.

No look dump is committed yet (packet A2), so none is cited. Once A2 lands, style rows among `port`
(radius, border, padding, font) may move to `covered` by a named dump.

Web-only branches that go with the web driver and have no row: `ade-v2-notes` `expectToolbar` web
branch, `rich-editor` choice in the Add popover, `aria-roledescription` choice in
`ade-v2-proof-chain`. `ui-leftovers` "the notes toolbar toggles expose aria-pressed" is dropped: no formatting
toolbar on GPUI, by the owner's decision (quote in `P968.md` 5.3).

| Test (`apps/kira-space/tests/ui/`) | Claim in title | Verdict | Evidence or claim to port |
|---|---|---|---|
| `ade-v2-last-said-layout.spec.ts`:27 | the Main tab box is two lines for short, long, empty and placeholder text | ported | the same test runs on GPUI |
| `ade-v2-last-said-layout.spec.ts`:71 | the plan card clamps at two lines and keeps its height | ported | the same test runs on GPUI; found the plan card box had no two-line height, fixed |
| `ade-v2-last-said.spec.ts`:89 | the reply is phrasing content, named apart from the tab button | ported | the same test runs on GPUI (accessible name); element kind and describedby stay in a browser-only helper |
| `ade-v2-notes.spec.ts`:322 | a note entry is padded 6px | ported | the same test runs on GPUI; found the inset card padded 8px, fixed |
| `ade-v2-plan.spec.ts`:126 | weekend bands carry the hatched pattern; workdays do not | ported | the same test runs on GPUI (hatch mark) |
| `ade-v2-plan.spec.ts`:244 | a long card title is cut to one line with an ellipsis | ported | the same test runs on GPUI |
| `ade-v2-plan.spec.ts`:510 | a card is a 6px rounded box with a 1px edge in its task colour on the plan ground, 8px from its same-day neighbour | ported | the same test runs on GPUI |
| `ade-v2-plan.spec.ts`:593 | the open task is framed by its border colour alone, on cards and spans | ported | the same test runs on GPUI |
| `ade-v2-plan.spec.ts`:638 | pressing a card shows no ring, border or outline; keyboard focus still rings | ported | `ade-v2-plan.spec.ts` — pressing a card shows no ring; keyboard focus rings @desktop (GPUI card head had no ring: fixed) |
| `ade-v2-plan.spec.ts`:711 | plan cards use colour only for the edge, head band, status, problems and the repo chip | ported | `ade-v2-plan.spec.ts` — plan card colour is on the edge, head band, status, problems and repo chip only @desktop |
| `ade-v2-plan.spec.ts`:794 | the branch tooltip list rows sit 2px apart | ported | the same test runs on GPUI |
| `ade-v2-plan.spec.ts`:875 | a day's left bar has rounded ends | ported | the same test runs on GPUI |
| `ade-v2-plan.spec.ts`:930 | no element draws a date gutter | ported | the same test runs on GPUI |
| `ade-v2-pr-glyph.spec.ts`:135 | the pending dot pulses, and stops pulsing under reduced motion while staying visible | rust | kira-ui `controls::status` tests `a_pulsing_dot_animates`, `reduced_motion_stops_the_pulse`; a screenshot cannot hold motion. The app follows the OS setting (see consistency:312) |
| `ade-v2-proof-chain.spec.ts`:177 | the markdown step does not hide its overflow | ported | the same test runs on GPUI |
| `ade-v2-proof-chain.spec.ts`:184 | summary and step text select | ported | the same test runs on GPUI; found the text did not select, fixed |
| `ade-v2-retention.spec.ts`:15 | leaving ADE collects the shell and a return adds no duplicate tree | ported | `ade-v2-retention.spec.ts` leaving ADE releases its views and a return adds no duplicate tree @desktop; the web test keeps the garbage-collector claim |
| `ade-v2-shell-bar.spec.ts`:35 | at 1440px the top bar is one grid line | ported | the same test runs on GPUI (bar height and control centres) |
| `ade-v2-task-panel.spec.ts`:265 | a Main tab row is as tall as its minimum height | ported | the same test runs on GPUI |
| `ade-v2-task-row.spec.ts`:134 | a task card has a 1px edge in its colour (no left rail) and no outline | ported | the same test runs on GPUI |
| `ade-v2-task-row.spec.ts`:464 | a plan head keeps its key whole beside the title (${name}) | ported | the same test runs on GPUI |
| `ade-v2-task-step.spec.ts`:67 | a long step is cut to 20 characters and its tooltip holds the full name | ported | the same test runs on GPUI; found no 20ch cut and no details card for a step alone, fixed |
| `ade-v2-task-title-line.spec.ts`:34 | a long task title stays inside the colour band at every width and font size | ported | the same test runs on GPUI for the geometry; a GPUI input cuts the title with no ellipsis: accepted, web-only (main session, 2026-12-26); web keeps that assert |
| `agent-usage.spec.ts`:178 | the readout uses the interface font like the rest of the bar | ported | the same test runs on GPUI |
| `approvals-alignment.spec.ts`:517 | every Studio kind lines up | ported | the same test runs on GPUI (first text line is its middle: GPUI states no baseline); fixed footer button gap and the deny chord chip id |
| `approvals-alignment.spec.ts`:647 | task requests line up | ported | the same test runs on GPUI |
| `approvals-payload.spec.ts`:65 | an ADE approval does not load Monaco | browser | Monaco does not exist in the GPUI app, so there is no lazy editor bundle to load or not load. |
| `approvals-payload.spec.ts`:73 | a db.query approval loads Monaco | browser | Monaco does not exist in the GPUI app, so there is no lazy editor bundle to load or not load. |
| `automations-mcp.spec.ts`:339 | an agent run's log text selects | ported | the same test runs on GPUI; found log lines did not drag-select, fixed (drag picks lines, Cmd/Ctrl+C copies) |
| `capture.spec.ts`:119 | the selection covers the whole title on open | covered | `capture.spec.ts` — the title is focused and selected on open; a key replaces it |
| `capture.spec.ts`:157 | the selection covers the whole title of a pushed item | covered | `capture.spec.ts` — a pushed item refocuses its title, and a key replaces it |
| `consistency.spec.ts`:312 | reduced motion: dialogs skip animation, the loading Spinner keeps animate-spin | rust | kira-ui tests `controls::spinner` `a_spinner_turns_under_reduced_motion`, `controls::status` `reduced_motion_stops_the_pulse`, `overlay::dialog` `a_dialog_opens_at_rest` (GPUI dialogs have no entrance); a screenshot cannot hold motion. `kira-app` follows the OS setting live (Linux: settings portal; macOS: accessibility display options, not run on Linux) |
| `copy-icon-button.spec.ts`:65 | a rejected clipboard write puts the button in error tone | browser | a GPUI clipboard write cannot fail (`write_to_clipboard` returns nothing), so there is no rejection to show |
| `docker-logs-copy.spec.ts`:12 | docker logs: a live follow keeps the newest 20000 lines and a selection copies exactly | ported | the same test runs on GPUI |
| `focus-ring.spec.ts`:32 | settings dialog Input and Button focus rings never animate | browser | GPUI has no CSS transitions, so a focus ring cannot animate. |
| `network-offline.spec.ts`:16 | a raw mutation runs after the window goes offline | browser | The GPUI app reaches the backend over pipes, not the webview's network stack, so an OS offline event cannot pause a mutation. |
| `operations.spec.ts`:342 | each copy action writes the clipboard once | browser | two writes of the same text to a native clipboard cannot be told from one, by a user or the test platform |
| `panel-resize.spec.ts`:80 | project panel handle: a release the splitter never sees still ends the drag | rust | kira-ui `panel::split::tests::a_lost_mouse_up_ends_the_drag`; found the divider kept following after a lost release, fixed in vendored gpui-base |
| `repo-commit-meta.spec.ts`:78 | the expanded commit body sits in a pane that scrolls | ported | the same test runs on GPUI |
| `repo-config-file.spec.ts`:47 | the file text is highlighted as YAML | ported | the same test runs on GPUI |
| `repo-config-form.spec.ts`:62 | the YAML tab stays highlighted after a form edit | ported | the same test runs on GPUI |
| `repo-file-tree.spec.ts`:33 | a double click event opens a pinned diff tab | covered | `repo-file-tree.spec.ts` — a double click on a tree row pins its diff tab |
| `repo-file-tree.spec.ts`:42 | the status letter is smaller than its row | ported | the same test runs on GPUI (GPUI now marks the file name `file-tree-name`) |
| `repo-floating-geometry.spec.ts`:15 | a tooltip flips above a trigger with no room below | ported | `studio/tooltips.spec.ts` a status bar trigger opens its tooltip above @desktop |
| `repo-graph-branch-order.spec.ts`:129 | sibling branches that interleave render contiguously, each with a real edge to the fork | rust | kira-git-state `graph/display_order_tests.rs` `interleaving_siblings_become_contiguous`; `graph/layout_store_tests.rs` `every_row_gets_exactly_the_edges_that_cross_it` |
| `repo-graph-change-request-index.spec.ts`:140 | a quick blur and focus sends one sync request | ported | the same test runs on GPUI |
| `repo-graph-columns.spec.ts`:87 | the date column fits its widest rendering | ported | the same test runs on GPUI |
| `repo-graph-columns.spec.ts`:145 | Git graph font size scales grid text | ported | the same test runs on GPUI |
| `repo-graph-columns.spec.ts`:186 | every cell shows a pointer cursor | ported | the same test runs on GPUI (the roving tabindex half stays browser-only) |
| `repo-graph-columns.spec.ts`:276 | a second chunk at the same lane count keeps the header columns | ported | the same test runs on GPUI (the DOM node identity half stays browser-only) |
| `repo-graph-keep-state.spec.ts`:291 | the kept graph and detail pane stay the same DOM nodes until the workspace closes | ported | the same test runs on GPUI: scroll, selection and expanded body (DOM node identity stays browser-only) |
| `repo-graph-lines.spec.ts`:132 | first-ever mount: lane lines paint, and survive a row click and a scroll | ported | the same test runs on GPUI (lane pixels) |
| `repo-graph-lines.spec.ts`:155 | restored tab with a persisted graph width below the column minimum still paints lanes | ported | the same test runs on GPUI (lane pixels) |
| `repo-graph-paging.spec.ts`:240 | outer-lane commits keep their node across scroll, click and Load more | rust | kira-git-state `graph/layout_store_tests.rs` `every_row_gets_exactly_the_edges_that_cross_it`; `graph/lanes_tests.rs` `a_branch_out_edge_that_converges_keeps_its_run_lane` |
| `repo-graph-paging.spec.ts`:261 | a merge's second-parent line keeps its own lane, before and after Load more | rust | kira-git-state `graph/lanes_tests.rs` `a_merge_in_converges_in_one_pass_and_across_pages` |
| `repo-graph-paging.spec.ts`:328 | columns resized wide never push the graph out of view | ported | the same test runs on GPUI (graph marks) |
| `repo-graph-paging.spec.ts`:363 | a resized graph column keeps every node after Load more | ported | the same test runs on GPUI (graph marks) |
| `repo-graph-stream-lanes.spec.ts`:19 | rows never render without their lanes while later chunks keep streaming in | ported | the same test runs on GPUI (drawn cells after each chunk) |
| `repo-workspace.spec.ts`:880 | the Git panel top-level tabs render at 4px radius with normal letter spacing (P121 S1) | ported | the same test runs on GPUI (letter spacing: GPUI text has none to set) |
| `resize-handle-color.spec.ts`:80 | line handle: grey idle divider, grey hover, grey drag | ported | the same test runs on GPUI |
| `resize-handle-color.spec.ts`:94 | monaco sash hover border is grey | covered | `repo-workspace.spec.ts` — the split of a side-by-side diff drags: the GPUI `diff-sash` turns grey under the pointer and while dragged (no Monaco, so no sash token) |
| `resize-handle-color.spec.ts`:105 | slickgrid column handle: grey hover, grey drag | ported | the same test runs on GPUI; found the column handle drew no hover or drag line, fixed |
| `selection-colour.spec.ts`:54 | text selection is the grey --kira-select-text | ported | `selection-colour.spec.ts` — selected field text is drawn on the grey --kira-select-text @desktop |
| `selection-colour.spec.ts`:188 | a keyboard-focused checked switch rings 2px outside its edge | ported | the same test runs on GPUI; found the ring lost on a checked switch, fixed |
| `shortcut-hints.spec.ts`:181 | title bar buttons: tooltip on hover and on keyboard focus, aria-keyshortcuts | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › title bar buttons: tooltip on hover and on keyboard focus, aria-keyshortcuts (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:204 | studio: the new-connection button shows the module chord | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › studio: the new-connection button shows the module chord (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:209 | api: panel buttons, start screen and menus show New, Import and Environments | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › api: panel buttons, start screen and menus show New, Import and Environments (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:251 | automations, ADE and git: the module chord shows on each New control | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › automations, ADE and git: the module chord shows on each New control (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:273 | ADE add button shows the new chord | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › ADE add button shows the new chord (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:283 | data view and console controls show their chords | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › data view and console controls show their chords (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:307 | HTTP request controls and the active tab close button show their chords | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › HTTP request controls and the active tab close button show their chords (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:333 | dialog header X and commit buttons show Esc, Shift+Esc and the commit chord | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › dialog header X and commit buttons show Esc, Shift+Esc and the commit chord (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:370 | dialog X: open focus shows no chord, Tab focus does | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › dialog X: open focus shows no chord, Tab focus does (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:385 | dialog X: a dialog opened by mouse after an earlier Tab shows no tooltip, first Esc closes it | covered | `shortcut-hints.spec.ts` — contract: shortcut hints, macOS › dialog X: a dialog opened by mouse after an earlier Tab shows no tooltip, first Esc closes it (tag is for the Linux user-agent twin only) |
| `shortcut-hints.spec.ts`:426 | git repo row menu: Open, Rename and Remove show their chords right-aligned | ported | the same test runs on GPUI |
| `shortcut-hints.spec.ts`:437 | studio project row menu shows right-aligned chords | ported | the same test runs on GPUI |
| `studio/api-field-caret.spec.ts`:137 | ${kind.name}: native control owns glyphs and caret | browser | GPUI fields draw glyphs and caret in one element; there is no native control under a painted overlay to drift from it. |
| `studio/api-field-caret.spec.ts`:149 | grpc-target and grpc-metadata-value: native control owns glyphs and caret | browser | GPUI fields draw glyphs and caret in one element; there is no native control under a painted overlay to drift from it. |
| `studio/api-field-caret.spec.ts`:162 | multi-line cell keeps native Up/Down; one-line cell still steps rows | ported | the same test runs on GPUI |
| `studio/api-ui-consistency.spec.ts`:156 | a disabled Call button dims via opacity, not an unreadable label on a full-strength fill (D3) | ported | the same test runs on GPUI |
| `studio/api-ui-consistency.spec.ts`:419 | the request body: a resolved {{variable}} has a colour of its own | ported | the same test runs on GPUI (tint behind the reference) |
| `studio/api-ui-consistency.spec.ts`:456 | the request body {{variable}} hover escapes the editor pane and adopts the coordinated z-index (G20 D7) | ported | the same test runs on GPUI (no z-index: a deferred layer) |
| `studio/api-ui-consistency.spec.ts`:602 | a placeholder is muted text, and the elapsed caption is secondary (muted) text, never disabled (D8/D9) | ported | the same test runs on GPUI (placeholder pixels) |
| `studio/approvals-exec-layout.spec.ts`:260 | the raw command toggle is not upper-cased by style | ported | the same test runs on GPUI |
| `studio/approvals-sections.spec.ts`:110 | an opened stored row is laid out as a grid | covered | `studio/approvals-sections.spec.ts` — an opened stored row puts its field in the same column (GPUI has no `display` property). |
| `studio/autocomplete.spec.ts`:234 | Mongo filter row — the FILTER label lights up once a filter applies | ported | the same test runs on GPUI |
| `studio/autocomplete.spec.ts`:328 | Mongo document row — Copy document surfaces a rejected clipboard write | browser | GPUI `write_to_clipboard` returns nothing and cannot fail, so there is no rejection to surface. |
| `studio/autocomplete.spec.ts`:437 | autocomplete — both popups use the same data font (D8) | ported | the same test runs on GPUI |
| `studio/budgets.spec.ts`:257 | interaction budgets — scroll, cell→editor, cached tab switch, cached tree expand | bench | Held. Scroll: `grid` `draw_p50_ms` <= 16 (worst case 6.43) and `draw_max_ms` <= 80 (9.93). `tests/perf/gpui/budgets.spec.ts`: cell→editor p95 <= 50 (14.3), cached tab switch p95 <= 50, the product budget, tighter than the web's asserted 300 (15.3), cached tree expand p95 <= 50 (8.7). Find key: `editor-large` <= 50 ms |
| `studio/cell-editor.spec.ts`:634 | cell editor — selecting another cell keeps the same editor | ported | the same test runs on GPUI (open find bar stays) |
| `studio/consistency-docker-automations.spec.ts`:94 | docker origin icons are codicons, not lucide svgs | ported | the same test runs on GPUI (the lucide and row shadow halves stay browser-only) |
| `studio/control-sizing.spec.ts`:64 | the control height variables hold the sizes the boxes are held to | covered | `studio/control-sizing.spec.ts` — pager toolbar row one height, .md family one height, view-head band and toolbar one height (boxes held to the same constants) |
| `studio/control-sizing.spec.ts`:262 | the SQL filter input renders the reference 1px focus ring (P122) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:277 | a stock Input renders the shared 1px focus ring, not the old halo (P122) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:287 | the InputGroup default box renders the shared 1px focus ring, not the old halo (P122) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:303 | a Button renders the shared 1px focus ring on keyboard focus, not the old halo (P122) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:313 | a raw <button> with no outline utility renders the shared 1px focus ring (P122) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:326 | the page-size picker renders as one connected segmented row (P121 S23, P262) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:362 | the HTTP request pane toggle items are rounded (P121 S14) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:374 | the row-density ToggleGroup keeps a connected outline with 4px outer corners (P121 S4) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:453 | console result tabs use the tab-strip type size (P121 T4) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:483 | the chrome type scale renders --kira-t-sm/md/lg on their assigned roles (P123) | ported | the same test runs on GPUI |
| `studio/control-sizing.spec.ts`:520 | the SQL grid still tracks Data font size after the chrome scale lands (P123) | ported | the same test runs on GPUI |
| `studio/dbmcp-approval.spec.ts`:290 | a long statement wraps inside its editor | ported | the same test runs on GPUI |
| `studio/dbmcp-approval.spec.ts`:301 | contract: the statement is syntax highlighted | ported | the same test runs on GPUI |
| `studio/font-roles.spec.ts`:61 | font-roles — data surfaces render in the data font, not the interface font (F6) | ported | the same test runs on GPUI |
| `studio/font-roles.spec.ts`:89 | font-roles — chrome renders in the interface font, and it differs from the data font (F7/D3) | ported | the same test runs on GPUI |
| `studio/http-request.spec.ts`:635 | Http request — a grow field wraps its textarea and overlay onto the same lines | ported | the same test runs on GPUI (textarea and overlay alignment stays browser-only: GPUI draws one element) |
| `studio/leaks.spec.ts`:188 | leak sweep — tab/store symmetry, connection delete purges the tree | ported | `studio/leaks.spec.ts` deleting a connection drops its tabs and their stored state @desktop (found and fixed: GPUI kept them); closing data, console, definition, repeated, document, browse, key-value, stream, gRPC and HTTP tabs returns the live entities to baseline, per type and exactly, in the five "closing ... tabs" tests @desktop (held, no leak found) |
| `studio/mode-switch.spec.ts`:316 | a mode tab’s icon renders at its own design size, centred in its tab (P22 D5/D6, P438) | ported | `studio/mode-switch.spec.ts` a mode tab’s icon is 16px and centred in its tab @desktop (web ink bounds are web only) |
| `studio/perf.spec.ts`:41 | perf tripwires — scroll frame time, DOM cell bound, retained bytes | bench | `grid` `draw_p50_ms` <= 16, `rss_mib` <= 260, 100k and 1M rows within 1 ms |
| `studio/proof-grid-lines.spec.ts`:39 | table cells draw grid lines | ported | `studio/proof-grid-lines.spec.ts` table cells draw grid lines in the grid line colour @desktop |
| `studio/proof-grid-lines.spec.ts`:55 | key-value rows draw lines | ported | same spec, key-value rows are ruled @desktop (found rows ruled in the border colour, fixed) |
| `studio/proof-grid-lines.spec.ts`:72 | document rows draw lines | ported | same spec, document rows are ruled @desktop (same fix) |
| `studio/proof-image.spec.ts`:29 | contract: an image step draws each stored format | ported | `studio/proof-image.spec.ts` each stored format decodes and is drawn under its description @desktop |
| `studio/proof-image.spec.ts`:50 | contract: an image step fits the window | ported | `studio/proof-image.spec.ts` a tall picture stays inside the window at its full height @desktop |
| `studio/proof-image.spec.ts`:99 | contract: saving writes a PNG of the image step | ported | `studio/proof-image.spec.ts` contract: an image step saves a PNG @desktop |
| `studio/proof-markdown.spec.ts`:129 | contract: the drawn svg holds no script, image or outside link | rust | kira-markdown `render.rs` `an_svg_reaching_outside_is_refused`; `source.rs` `nothing_that_loads_or_leaves_survives` |
| `studio/proof-markdown.spec.ts`:151 | contract: a remote image node is never fetched | rust | kira-markdown `source.rs` `nothing_that_loads_or_leaves_survives`; `render.rs` `a_diagram_cannot_load_files_or_override_the_theme` |
| `studio/proof-markdown.spec.ts`:258 | contract: the copied screenshot holds the markdown | rust | `kira-data` `proof::shot::frame` `a_markdown_step_is_drawn_with_its_table` (GPUI redraws the picture from state; a spec cannot read a clipboard image); `studio/proof-shot.spec.ts` the drawn screenshot matches the pane: markdown |
| `studio/proof-window.spec.ts`:55 | the explanation and summary show in full at the larger size | ported | the same test runs on GPUI |
| `studio/proof-window.spec.ts`:178 | proof text selects | ported | `studio/proof-window.spec.ts` proof header and step text select @desktop (fixed: they did not) |
| `studio/proof-window.spec.ts`:190 | proof document text selects | ported | `studio/proof-window.spec.ts` proof document values select @desktop (fixed: they did not) |
| `studio/proof-window.spec.ts`:332 | a restored result scroll renders at rest, not as a fling | ported | `studio/proof-window.spec.ts` a restored result scroll returns with its rows drawn @desktop; the fling half is the web list's velocity runway, which the GPUI grid has not |
| `studio/proof-window.spec.ts`:373 | the copied screenshot matches the screen, scroll and highlight included | rust | `kira-data` `proof::shot::frame` `the_scroll_and_the_selected_cell_are_drawn` (GPUI redraws the picture from state, so there is no screen to compare pixels with); `studio/proof-shot.spec.ts` the drawn screenshot matches the pane: a scrolled table with a chosen cell and its editor |
| `studio/proof-window.spec.ts`:415 | the copied screenshot includes an open cell editor | rust | `kira-data` `proof::shot::frame` `an_open_cell_editor_is_drawn_under_the_result`; `studio/proof-shot.spec.ts` the drawn screenshot matches the pane: a scrolled table with a chosen cell and its editor |
| `studio/proof-window.spec.ts`:440 | save screenshots writes every tab into a new Desktop folder with no picker | ported | the same test runs on GPUI |
| `studio/proof-window.spec.ts`:489 | the menu shows and changes the save location | ported | `studio/proof-window.spec.ts` the menu shows and changes where screenshots go @desktop (fixed: the path drew in capitals) |
| `studio/scroll-trace.spec.ts`:35 | __kiraScrollTrace — inert until start(), documented shape on stop() | browser | `__kiraScrollTrace` is a hook of the web renderer; GPUI has no such global. |
| `studio/slick-grid-layers.spec.ts`:68 | P848 — fast scroll mounts grid rows without compositor layers | browser | The claim is about WebKit compositor layers, which GPUI does not have. |
| `studio/slick-grid-layers.spec.ts`:132 | P859 — sideways and diagonal scroll restyle the gutter, not the grid | browser | The claim is about browser restyle work on a gutter, which GPUI does not do. |
| `studio/slick-grid.spec.ts`:112 | SlickGrid spike — §7.4(a)'s eight sandbox-provable exit criteria | bench | `grid` `draw_p50_ms` <= 16 and same-cost 100k/1M rows; `idle_draws` 0. Style-tag and retention-global criteria are web only |
| `studio/slick-grid.spec.ts`:276 | P22 iter2-pacing — a catch-up render never shares a frame with a scroll-driven one | bench | `grid` `draw_p50_ms` <= 16 per scrolled frame; GPUI has no separate catch-up render |
| `studio/slick-grid.spec.ts`:325 | P22 iter2-pacing — tearing down the grid with a catch-up render still armed | bench | `growth` `survivors` 0 (grid views dropped) |
| `studio/slick-grid.spec.ts`:375 | P22 postscript — a scroll event anywhere in the document after grid teardown never throws | browser | GPUI grid registers no document-wide listener; its subscriptions drop with the view. |
| `studio/slick-grid.spec.ts`:404 | P22 postscript follow-up — grid teardown actually removes the document scroll listener, not just avoids throwing | bench | `growth` `survivors` 0 (grid views dropped) |
| `studio/slick-grid.spec.ts`:505 | P22 iter2-onset — a fresh gesture sizes its runway from that gesture, not from before it | bench | `grid` `draw_p50_ms` <= 16; runway sizing is SlickGrid internal |
| `studio/slick-grid.spec.ts`:566 | P22 Pass B C6 — select-all completes within the 150ms sandbox gate, wide and tall | ported | `studio/slick-grid.spec.ts` select-all completes within 150 ms, wide and tall @desktop |
| `studio/slick-grid.spec.ts`:622 | P22 Pass B C12 T7 — select-all stays within the 150ms sandbox gate with 10 000 search matches active | ported | `studio/slick-grid.spec.ts` select-all works with 10 000 search matches, counted with digit grouping @desktop, now timed at 150 ms |
| `studio/slick-grid.spec.ts`:733 | P22 Pass B C9 — the pacing invariant holds with N staged insert rows on screen | bench | `grid` `draw_p50_ms` <= 16; add an insert-rows case only if owner wants it |
| `studio/slick-grid.spec.ts`:811 | P182 — the gutter moves with the rows in the same task as a scrollTop write and stays pinned when scrolled right | browser | GPUI draws gutter and rows from one scroll offset in one frame, so they cannot move in different tasks. |
| `studio/slick-grid.spec.ts`:983 | P22 Pass B follow-up — a column-resize drag does not force a full grid rebuild (finding 5) | ported | `studio/slick-grid.spec.ts` a column-resize drag keeps the scroll, the selection and the open editor @desktop |
| `studio/slick-grid.spec.ts`:1184 | P16 D3/D4 — a column min-width knows what its header renders, and overscroll agrees on all four edges | ported | `studio/slick-grid.spec.ts` a column min width fits its header, and no edge scrolls past its end @desktop |
| `studio/slick-grid.spec.ts`:1280 | P182 — header columns move with the body in the same task as a scrollLeft write, with no JS sync | browser | GPUI draws header and body from one scroll offset in one frame, so no sync can lag. |
| `studio/slick-grid.spec.ts`:1329 | P848 — fast vertical scroll keeps the viewport covered and the gutter pinned without sticky | ported | `studio/slick-grid.spec.ts` rows fill the viewport right after each fast vertical scroll, gutter pinned @desktop (held: rows reach both edges within 1 px after 16 jumps of 600 and 2000 px) |
| `studio/sqs-poll-visibility.spec.ts`:104 | moving window focus never polls | ported | same test: moving window focus never polls |
| `studio/tabs.spec.ts`:164 | the overflowing tab strip does not hide its overflow | covered | `studio/tabs.spec.ts` — the tab strip scrolls once tabs overflow it (P31 D6/D7) |
| `studio/tooltips.spec.ts`:242 | tooltips — flips below the trigger when there is no room above | ported | `studio/tooltips.spec.ts` a title bar trigger opens its tooltip below @desktop |
| `studio/tooltips.spec.ts`:273 | tooltips — shifts back on-screen near a horizontal viewport edge | ported | same test: the last title bar button's tooltip stays inside the window |
| `studio/workbench.spec.ts`:5 | the workbench is inset from the window edge on two sides, none from the title bar (P31 D8) | ported | `studio/workbench.spec.ts` the workbench is inset from the window edge on the sides and bottom only @desktop |
| `studio/workbench.spec.ts`:28 | the scrollbar corner is not left at Chromium's opaque-white default (P42 F17) | browser | The claim is about Chromium/WebKit's scrollbar-corner pseudo-element, which GPUI does not have. |
| `terminal-links.spec.ts`:20 | container resizes that keep the grid send no resize; a real change sends one | ported | `terminal-links.spec.ts` window resizes that keep the grid send no resize; a real change sends one @desktop |
| `terminal-paste.spec.ts`:8 | a native paste carrying ESC reaches the pty without it | covered | `apps/kira-space-gpui/specs/terminal.spec.ts` — paste with and without bracketed mode strips control characters |
| `ui-leftovers.spec.ts`:513 | right-click on a KeyValue row selects it before the menu shows | ported | `ui-leftovers.spec.ts` a right click on a KeyValue row selects it as the menu shows @desktop (fixed: it did not) |
| `ui-leftovers.spec.ts`:682 | a tooltip layer sits above TextPromptDialog | browser | GPUI paints a native tooltip after every deferred layer, the dialog included, so a tooltip cannot sit under it |
| `ui-leftovers.spec.ts`:711 | tree rows and toolbar buttons use the default cursor; a link button uses pointer | ported | same test (fixed: every enabled GPUI button, menu row and tab took the pointing hand) |
| `window-chrome.spec.ts`:81 | the title bar title sits inside the drag region, clear of the window controls | ported | `window-chrome.spec.ts` the title bar title sits inside the drag region, clear of the window controls @desktop |
| `window-chrome.spec.ts`:230 | the metrics readout takes the interface font and its tooltip the elevated ground | ported | the same test runs on GPUI |

## 2. Unit specs (5.6)

184 specs. `scripts/`, `site/`, `tests/mobile` and `tests/twins` specs are tooling or phone and are
not listed.

"Module stays" means reached from `frontend/mobile` or `tests/mobile` imports (checked by import
walk; knip in packet D decides). Plan 5.6 also keeps three specs that walk does not reach. Checked:

- `ade-v2-link-groups`: `linkGroups.ts` is imported by the old desktop ADE components only. It goes
  with them; kira-ade-state `links.rs` tests hold its cases.
- `frame-golden`: `@shared/protocol/frame` is imported by `studio/bridge/port.ts` only. It goes
  with the old app; kira-wire `tests/frames.rs` `golden_frames_read_back` holds all eight frames.
- `ipc-fixture-sync`: keep. It reads no old-app module: it compares `tests/ipc/*.fixture.ts`, which
  UI specs still import on GPUI, with Go's `ipcfixture/testdata`.

`none` means no Rust or Go test found. It does not block unless marked: the plan blocks on parsers
and boundary arithmetic (diff, hunks, graph lanes, SQL split, curl, paging). Rows marked "add a
test" are parser-like and recommended for P966.

| Spec | Rust or Go holder |
|---|---|
| `unit/ade-notes-markdown.spec.ts` | none |
| `unit/ade-v2-board-parity.spec.ts` | kept: module stays for phone |
| `unit/ade-v2-branch-fold.spec.ts` | kept: module stays for phone |
| `unit/ade-v2-dialog.spec.ts` | kira-ade-state `turn.rs` `a_stop_counts_only_after_the_delivered_prompt_submits`, `a_terminal_is_over_only_once_seen_live_then_absent` (turn watch only; compose text and override rule: none) |
| `unit/ade-v2-dropplan.spec.ts` | kira-ade-state `board/drop.rs` `a_move_inserts_before_the_target_or_appends`, `a_shift_lands_before_the_first_task_of_the_day`, `drops_refuse_closed_days_and_move_otherwise` |
| `unit/ade-v2-link-groups.spec.ts` | removed with its module: kira-ade-state `links.rs` tests |
| `unit/ade-v2-plan-model-memo.spec.ts` | none: web render memo |
| `unit/ade-v2-refetch-gate.spec.ts` | kept: module stays for phone |
| `unit/ade-v2-timeline.spec.ts` | kept: module stays for phone |
| `unit/blame-line-controller.spec.ts` | kira-core `work/blame.rs` `a_late_release_does_not_blank_a_newer_claim` (supersede only; abort-not-cached: none) |
| `unit/colour-palette.spec.ts` | kept: module stays for phone |
| `unit/editors-shared-model-refcount.spec.ts` | none: Monaco model sharing |
| `unit/git-repo-holds.spec.ts` | kira-git-state `client_tests.rs` `holds_of_one_path_share_an_open_and_close_once` |
| `unit/git-transport-bound.spec.ts` | kira-git-state `session.rs` `closing_the_workspace_closes_the_repository` (release only; abort and reset retry: none) |
| `unit/go-ts-vocabulary-parity.spec.ts` | none: parity ends with the TS side |
| `unit/mobile-plan-order.spec.ts` | kept: module stays for phone |
| `unit/mock-runtime-bindings.spec.ts` | kept: phone mock reads the same map |
| `unit/move-block.spec.ts` | kept: module stays for phone |
| `unit/repo-file-tab-revision.spec.ts` | kira-core `tabs/tests.rs` `a_preview_open_replaces_the_slot_tab_in_its_place`, `reusing_a_permanent_diff_as_a_preview_keeps_it_permanent` (identity per revision and branch: none) |
| `unit/repo-go-to-file-handler.spec.ts` | kira-git-state `diff.rs` `lines_map_inside_and_outside_the_hunks` |
| `unit/repo-review-diff-tab.spec.ts` | kira-core `tabs/tests.rs` `a_preview_open_replaces_the_slot_tab_in_its_place`, `reusing_a_permanent_diff_as_a_preview_keeps_it_permanent` (identity per revision and branch: none) |
| `unit/repo-tab-slots.spec.ts` | kira-core `tabs/tests.rs` `a_preview_open_replaces_the_slot_tab_in_its_place`, `reusing_a_permanent_diff_as_a_preview_keeps_it_permanent` (identity per revision and branch: none) |
| `unit/repo-tree-sort-collator.spec.ts` | kira-i18n `collate.rs` `digits_by_value_case_and_accents_ignored`; kira-review `model.rs` `folders_come_first_and_a_collapsed_one_hides_its_rows` |
| `unit/search-insert-not-deep-reactive.spec.ts` | none: Vue reactivity cost |
| `unit/studio/api-collection-drop.spec.ts` | kira-studio `api/order.rs` `zones_split_rows`, `placement_lands_or_refuses` |
| `unit/studio/api-collections-delete-orphans-cache.spec.ts` | none |
| `unit/studio/api-collections-search-debounce.spec.ts` | none |
| `unit/studio/api-copy-curl-reveal-cancel.spec.ts` | kira-core `view/reveal.rs` `an_answer_to_a_forgotten_key_is_dropped`, `a_yes_after_the_key_moved_on_calls_nothing`, `a_value_is_held_for_the_whole_grace_and_no_longer` |
| `unit/studio/api-secret-reveal-expiry-round2.spec.ts` | kira-core `view/reveal.rs` `an_answer_to_a_forgotten_key_is_dropped`, `a_yes_after_the_key_moved_on_calls_nothing`, `a_value_is_held_for_the_whole_grace_and_no_longer` |
| `unit/studio/api-server-state-refresh.spec.ts` | kira-query `acceptance.rs` `two_views_share_one_call`, `invalidate_during_a_call_discards_the_old_answer`, `an_event_before_the_snapshot_wins` |
| `unit/studio/api-variables-delete-eviction.spec.ts` | none |
| `unit/studio/api-variables-ensure-load-race.spec.ts` | kira-query `acceptance.rs` `two_views_share_one_call`, `invalidate_during_a_call_discards_the_old_answer`, `an_event_before_the_snapshot_wins` |
| `unit/studio/api-variables-reveal-grace-expiry.spec.ts` | kira-core `view/reveal.rs` `an_answer_to_a_forgotten_key_is_dropped`, `a_yes_after_the_key_moved_on_calls_nothing`, `a_value_is_held_for_the_whole_grace_and_no_longer` |
| `unit/studio/autocomplete-tokenizers.spec.ts` | `kira-api` `a_hyphenated_header_name_is_completed_as_one_word` (header-name token) |
| `unit/studio/beautify-depth.spec.ts` | kira-studio `beautify/tests.rs` `corpus_matches_the_web_golden`, `extreme_nesting_is_refused` |
| `unit/studio/beautify-lossless.spec.ts` | kira-studio `beautify/tests.rs` `corpus_matches_the_web_golden`, `extreme_nesting_is_refused` |
| `unit/studio/bridge-port.spec.ts` | kira-backend `sidecar/tests.rs` `a_dropped_call_cancels_and_its_late_result_is_ignored`, `interleaved_chunks_reach_their_calls_and_events_come_before_the_result` |
| `unit/studio/bridge-unwrap.spec.ts` | kira-backend `sidecar/tests.rs` `a_dropped_call_cancels_and_its_late_result_is_ignored`, `interleaved_chunks_reach_their_calls_and_events_come_before_the_result` |
| `unit/studio/browse-key-types.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/chunked-text.spec.ts` | none (web chunking for the renderer) |
| `unit/studio/column-widths-cache.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/console-auto-explain-race.spec.ts` | none |
| `unit/studio/console-auto-explain-worst.spec.ts` | none |
| `unit/studio/console-column-widths-session.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/console-explain-embedded-semicolon.spec.ts` | kira-studio `sql/tests.rs` `split_lexical_regimes`, `split_offsets_and_cursor`, `split_compound_blocks`, `split_delimiter_directive` |
| `unit/studio/console-format.spec.ts` | kira-studio `sql/tests.rs` `format_never_changes_a_literal`; kira-data `console/language/tests.rs` `mongo_arguments_reindent_and_keep_constructors` |
| `unit/studio/console-mongo-brackets.spec.ts` | kira-data `console/language/tests.rs` `mongo_lint_marks_the_fault` |
| `unit/studio/console-overlapping-explain-clobber.spec.ts` | none |
| `unit/studio/console-result-cap.spec.ts` | kira-data `console/run/tests.rs` `eviction_spares_the_run_just_landed` |
| `unit/studio/console-root-completion.spec.ts` | kira-studio `sql/service_tests.rs` `completion_follows_the_position` (root schema resolution: none) |
| `unit/studio/console-run-after-tab-close.spec.ts` | kira-data `console/run/tests.rs` `a_stopped_or_superseded_run_changes_nothing` |
| `unit/studio/console-stop-auto-explain.spec.ts` | kira-data `console/run/tests.rs` `a_stopped_or_superseded_run_changes_nothing` |
| `unit/studio/console-stop-explain-resolves-anyway.spec.ts` | kira-data `console/run/tests.rs` `a_stopped_or_superseded_run_changes_nothing` |
| `unit/studio/console-transaction.spec.ts` | kira-studio `sql/tests.rs` `what_a_run_leaves_open`, `what_ends_a_session`, `a_transaction_belongs_to_the_connection` |
| `unit/studio/credential-paste.spec.ts` | kira-studio `connections/paste/tests.rs` `reads_the_web_vectors`, `the_cap_parses_nothing`, `notes_and_debug_output_carry_no_secret`, `shell_expansion_is_never_applied` |
| `unit/studio/ddl-schema.spec.ts` | kira-studio `sql/service_tests.rs` `ddl_reads_types_flags_and_later_statements` |
| `unit/studio/document-byte-label.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/document-collapse-all-preserves-other-pages.spec.ts` | kira-studio `document/tests.rs` `lines_follow_the_toggled_paths` |
| `unit/studio/document-console-row-menu-lazy-snapshot.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/document-projection-menu-close.spec.ts` | kira-studio `document/tests.rs` `closing_the_fields_menu` |
| `unit/studio/document-row-height-cache.spec.ts` | kira-studio `document/tests.rs` `lines_follow_the_toggled_paths` |
| `unit/studio/e2e-real-build-lock.spec.ts` | none: goes with `tests/e2e-real` |
| `unit/studio/ejson.spec.ts` | kira-studio `document/tests.rs` `shell_text_of_every_wrapper`, `relaxed_unwraps_numbers_and_dates_only`, `plain_json_drops_every_annotation` |
| `unit/studio/find-ranges-memo.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/frame-golden.spec.ts` | removed with its module: kira-wire `tests/frames.rs` `golden_frames_read_back` |
| `unit/studio/grid-clipboard-formats-safety.spec.ts` | kira-grid `clipboard.rs` `hostile_values_stay_in_their_cell` |
| `unit/studio/grid-commit-double-submit.spec.ts` | none (second commit and mid-flight discard) |
| `unit/studio/grid-menu-projection-empty-guard.spec.ts` | none |
| `unit/studio/grid-paste-row-cell-kind-target.spec.ts` | kira-studio `pending.rs` `paste_from_the_second_new_row_keeps_the_first`, `paste_extends_past_the_page` (disjoint selection mapping: none) |
| `unit/studio/grid-pending-by-primary-key.spec.ts` | kira-studio `pending.rs` `edits_follow_the_key_and_a_loaded_value_unstages`, `settling_drops_saved_rows_and_asks_only_when_mixed`, `staging_nulls_skips_deleted_rows_and_unstages_loaded_nulls` |
| `unit/studio/grid-row-menu-lazy-snapshot.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/grid-rows-for-selection.spec.ts` | kira-grid `view.rs` `keys_move_the_selection_and_the_view` (rows of a range or disjoint selection: none) |
| `unit/studio/grid-rows-to-insert.spec.ts` | kira-grid `clipboard.rs` `insert_refuses_a_truncated_prefix`; kira-studio `sql/tests.rs` `vocabulary_and_quoting` |
| `unit/studio/grid-sort-terms.spec.ts` | kira-studio `view_op.rs` `typed_order_by_names_only_whole_known_columns` |
| `unit/studio/grid-sql-literal-escaping.spec.ts` | kira-studio `sql/tests.rs` `vocabulary_and_quoting` |
| `unit/studio/grid-stage-delete-idempotent.spec.ts` | kira-studio `pending.rs` `edits_follow_the_key_and_a_loaded_value_unstages`, `settling_drops_saved_rows_and_asks_only_when_mixed`, `staging_nulls_skips_deleted_rows_and_unstages_loaded_nulls` |
| `unit/studio/grid-staged-value-snapshot.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/grpc-stream-terminal-race.spec.ts` | none |
| `unit/studio/hover-markdown-escape.spec.ts` | none |
| `unit/studio/hover-value-caption.spec.ts` | kira-studio `beautify/tests.rs` `corpus_matches_the_web_golden`, `extreme_nesting_is_refused` |
| `unit/studio/http-send-tab-close-leak.spec.ts` | kira-core `behaviour/action.rs` `an_aborted_answer_does_not_touch_the_next_run` (cancel of the send on tab close: none) |
| `unit/studio/hydrate-then-subscribe.spec.ts` | kept: module stays for phone |
| `unit/studio/ipc-fixture-sync.spec.ts` | kept: it checks test fixtures, no old-app module |
| `unit/studio/kira-slick-grid.spec.ts` | kira-grid `layout.rs` `a_far_row_keeps_its_precision`, `the_end_shows_the_last_row_at_the_bottom`, `revealing_scrolls_only_as_far_as_needed` (SlickGrid overscan itself does not exist) |
| `unit/studio/mask-parity.spec.ts` | kept: module stays for phone |
| `unit/studio/match-index.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/mongo-sort-document-roundtrip.spec.ts` | kira-studio `document/tests.rs` `sort_text_round_trips` |
| `unit/studio/mongo-srv-uri.spec.ts` | none (Go `datagrip/jdbc_test.go` holds JDBC import only) |
| `unit/studio/page-navigation-in-flight-guard.spec.ts` | ported: kira-studio `view_op.rs` `a_press_while_a_page_loads_is_a_no_op` |
| `unit/studio/page-store-cell-cache.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/paint-spans-merge.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/parse-worker-client.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/resolve-column-order.spec.ts` | ported: kira-data `grid/source.rs` `a_stored_order_is_merged_with_the_page_columns` (memo claims are web reference stability) |
| `unit/studio/row-range-bounds.spec.ts` | kira-grid `layout.rs` `a_far_row_keeps_its_precision`, `the_end_shows_the_last_row_at_the_bottom`, `revealing_scrolls_only_as_far_as_needed` (SlickGrid overscan itself does not exist) |
| `unit/studio/row-values-visible-span.spec.ts` | kira-grid `view.rs` `keys_move_the_selection_and_the_view` (rows of a range or disjoint selection: none) |
| `unit/studio/run-state.spec.ts` | none |
| `unit/studio/scan.spec.ts` | none (web chunking for the renderer) |
| `unit/studio/schema-columns-effective.spec.ts` | none |
| `unit/studio/schema-ddl-cache.spec.ts` | kira-query `acceptance.rs` `two_views_share_one_call`, `invalidate_during_a_call_discards_the_old_answer`, `an_event_before_the_snapshot_wins` |
| `unit/studio/sigma-count-refresh.spec.ts` | none |
| `unit/studio/slick-data-source.spec.ts` | `kira-data` `filtered_and_inserted_rows_map_to_their_page_rows` (filtered and insert-row positions) |
| `unit/studio/slick-selection.spec.ts` | kira-grid `view.rs` `keys_move_the_selection_and_the_view` (rows of a range or disjoint selection: none) |
| `unit/studio/sql-cte-shadow.spec.ts` | none (CTE shadows a base table in diagnostics and hover) |
| `unit/studio/sql-hover-no-reparse.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/sql-keywords.spec.ts` | kira-studio `sql/tests.rs` `vocabulary_and_quoting` |
| `unit/studio/sql-lint.spec.ts` | kira-studio `sql/tests.rs` `lint_vectors` |
| `unit/studio/sql-split-delimiter.spec.ts` | kira-studio `sql/tests.rs` `split_lexical_regimes`, `split_offsets_and_cursor`, `split_compound_blocks`, `split_delimiter_directive` |
| `unit/studio/sql-split.spec.ts` | kira-studio `sql/tests.rs` `split_lexical_regimes`, `split_offsets_and_cursor`, `split_compound_blocks`, `split_delimiter_directive` |
| `unit/studio/sql-tokens.spec.ts` | kira-studio `sql/tests.rs` `token_tree` |
| `unit/studio/sqs-mutation-never-polls.spec.ts` | GPUI `studio/sqs-poll-visibility.spec.ts` — opening the tab never polls; only Poll reads (mutation reload rule: none) |
| `unit/studio/stream-count-honors-filter.spec.ts` | none |
| `unit/studio/stream-search-no-permanent-cache.spec.ts` | none |
| `unit/studio/tabs-save-retries-after-failure.spec.ts` | kira-core `tabs/save.rs` `a_failed_snapshot_stays_and_retries_only_on_the_next_save`, `a_save_queued_in_flight_supersedes_and_waits` |
| `unit/studio/tabs-save-serialized.spec.ts` | kira-core `tabs/save.rs` `a_failed_snapshot_stays_and_retries_only_on_the_next_save`, `a_save_queued_in_flight_supersedes_and_waits` |
| `unit/studio/timestamp-epoch-fraction.spec.ts` | kira-studio `celleditor/timestamp.rs` `only_a_plain_decimal_is_an_epoch`, `re_encoding_keeps_the_spelling` (years below 100: none) |
| `unit/studio/timestamp-two-digit-year.spec.ts` | kira-studio `celleditor/timestamp.rs` `only_a_plain_decimal_is_an_epoch`, `re_encoding_keeps_the_spelling` (years below 100: none) |
| `unit/studio/tree-state.spec.ts` | none: web cache, reactivity or worker cost |
| `unit/studio/view-op-disconnected-status.spec.ts` | kira-studio `view_op.rs` `only_the_current_request_lands` (disconnect leaves idle: none) |
| `unit/studio/view-state.spec.ts` | kira-query `acceptance.rs` `invalidate_during_a_call_discards_the_old_answer`, `an_error_keeps_the_old_data` |
| `unit/terminal-file-paths.spec.ts` | kept: module stays for phone |
| `api-core/test/go-ts-api-parity.spec.ts` | none: parity ends with the TS side |
| `api-core/test/http-curl-detect.spec.ts` | kira-api `curl/tests.rs` `only_a_curl_command_is_taken_from_a_paste` |
| `api-core/test/http-curl.spec.ts` | kira-api `curl/tests.rs` `tokenize_corpus`, `parse_corpus`, `get_query_matches_curl_on_the_wire`, `broken_and_quiet_commands` |
| `api-core/test/http-dynamic-fake.spec.ts` | none (every dynamic name generates a value) |
| `api-core/test/http-raw-generate-stored.spec.ts` | kira-api `raw_text/tests.rs` `a_generated_code_body_parses_back`, `an_unedited_apply_keeps_every_row`, `broken_text_is_refused` |
| `api-core/test/http-raw-merge-headers.spec.ts` | kira-api `raw_text/tests.rs` `a_generated_code_body_parses_back`, `an_unedited_apply_keeps_every_row`, `broken_text_is_refused` |
| `api-core/test/http-raw-parse.spec.ts` | kira-api `raw_text/tests.rs` `a_generated_code_body_parses_back`, `an_unedited_apply_keeps_every_row`, `broken_text_is_refused` |
| `api-core/test/http-substitution.spec.ts` | kira-studio `api/template.rs` `matches_the_case_file_the_backend_reads`; kira-studio `api/reference.rs` `a_pipeline_is_all_or_nothing`, `dynamic_beats_secret_beats_value` |
| `api-core/test/http-url.spec.ts` | kira-studio `api/url.rs` `parse_and_build_are_inverses`; kira-studio `api/template.rs` `an_unfilled_span_cannot_break_the_url` |
| `git-core/src/graph/displayOrder.spec.ts` | kira-git-state `graph/display_order_tests.rs` `interleaving_siblings_become_contiguous`, `a_fork_parent_loaded_later_gives_the_one_page_order`, `random_children_first_dags_stay_a_permutation_with_parents_below` |
| `git-core/src/graph/lanes.spec.ts` | kira-git-state `graph/lanes_tests.rs` `a_merge_in_converges_in_one_pass_and_across_pages`, `a_branch_out_edge_that_converges_keeps_its_run_lane` |
| `git-core/src/graph/rowPlan.spec.ts` | kira-git-state `graph/row_plan_tests.rs` `a_shared_ancestor_lands_in_the_first_tip_group_whatever_the_paging`, `a_long_branch_collapses_to_its_tip_and_a_placeholder`, `each_run_of_a_branch_collapses_on_its_own` |
| `git-core/src/model/diff.spec.ts` | kira-git-state `diff.rs` `lines_map_inside_and_outside_the_hunks`, `a_line_between_hunks_takes_the_shift_of_the_one_before_it`, `an_added_or_deleted_file_clamps_the_missing_side_to_the_first_line` |
| `git-core/src/model/operation.spec.ts` | kira-git-state `operation.rs` `a_half_done_operation_gates_moves_and_is_named` |
| `git-core/src/model/reviewRanges.spec.ts` | kira-git-state `review_ranges.rs` `ranges_merge_clamp_and_cover`, `selections_and_hunks_give_their_lines` |
| `git-core/src/model/status.spec.ts` | none |
| `git-core/src/model/tag.spec.ts` | none |
| `git-core/src/preflight/tag.spec.ts` | kira-git-state `ref_name.rs` `a_ref_name_git_would_misread_is_refused`, `an_existing_tag_needs_force_and_keeps_its_annotation` |
| `git-core/src/search/matcher.spec.ts` | kira-git-state `search_tests.rs` `toggles_decide_which_subjects_match`, `fields_and_the_sha_prefix`, `refs_match_names_annotations_and_change_requests` |
| `git-core/src/search/query.spec.ts` | kira-git-state `search_tests.rs` `toggles_decide_which_subjects_match`, `fields_and_the_sha_prefix`, `refs_match_names_annotations_and_change_requests` |
| `git-core/src/settings/schema.spec.ts` | none (Go `TestRepoSettings_GetSetRoundTrip` holds storage, not coercion) |
| `git-core/src/store/intern.spec.ts` | kira-git-state `store.rs` `a_later_page_resolves_the_parent_slot`, `a_page_out_of_order_or_past_the_dictionary_changes_nothing` |
| `git-core/src/store/shaTable.spec.ts` | kira-git-state `store.rs` `a_later_page_resolves_the_parent_slot`, `a_page_out_of_order_or_past_the_dictionary_changes_nothing` |
| `git-ipc/src/graphPlane.spec.ts` | kept: module stays for phone |
| `git-ipc/src/streamChannel.spec.ts` | kept: module stays for phone |
| `git-ui/src/graph/graphColumn.spec.ts` | none |
| `git-ui/src/graph/layoutStore.spec.ts` | kira-git-state `graph/layout_store_tests.rs` `every_row_gets_exactly_the_edges_that_cross_it` |
| `git-ui/src/graph/rowSvg.spec.ts` | none |
| `git-ui/src/icons/setiFileIcon.spec.ts` | kira-ui `icon/file.rs` `web_vectors` |
| `git-ui/src/lib/columnFit.spec.ts` | none |
| `git-ui/src/lib/dateFormat.spec.ts` | none |
| `git-ui/src/lib/fileTreeModel.spec.ts` | kira-review `model.rs` `a_chain_of_single_folders_is_one_row`, `folders_come_first_and_a_collapsed_one_hides_its_rows` |
| `git-ui/src/lib/menuModel.spec.ts` | kira-ui `overlay/menu.rs` `enter_runs_the_highlighted_row_and_skips_disabled` |
| `git-ui/src/lib/pickerModel.spec.ts` | none (branch picker order; `picker/rank.rs` tests rank generic options) |
| `git-ui/src/lib/refBadges.spec.ts` | none |
| `git-ui/src/lib/rowMenuModel.spec.ts` | none |
| `git-ui/src/lib/stashListModel.spec.ts` | none |
| `git-ui/src/state/buildCommitHits.spec.ts` | kira-git-state `search_tests.rs` `a_loaded_scan_caps_hits_and_reads_an_odd_prefix` (tail merge: none) |
| `git-ui/src/state/changeRequests.spec.ts` | kira-git-state `change_requests_tests.rs` `only_the_resting_selection_is_looked_up_and_disabled_sticks` |
| `git-ui/src/state/graphOrder.spec.ts` | kira-git-state `graph_order_tests.rs` `an_expanded_group_survives_while_its_rows_are_not_loaded`, `a_tip_past_the_loaded_history_keeps_its_old_sha` |
| `git-ui/src/state/graphView.spec.ts` | kira-git-state `graph_view_tests.rs` `a_repo_switch_during_a_load_never_walks_the_old_one`, `a_cancelled_load_still_reads_what_it_got`, `a_bad_page_walks_again_once` |
| `git-ui/src/state/ops.spec.ts` | kira-git-state `ops_tests.rs` `a_carry_that_stashed_nothing_leaves_the_users_stash`, `a_rejected_pull_after_a_stash_says_the_changes_are_stashed` |
| `git-ui/src/state/refs.spec.ts` | kira-git-state `refs_tests.rs` `an_older_reply_answered_last_is_dropped` |
| `git-ui/src/state/repo.spec.ts` | none |
| `git-ui/src/state/repoSettings.spec.ts` | none |
| `git-ui/src/state/repoStates.spec.ts` | kira-git-state `ops_tests.rs` `auto_stash_follows_the_repository_setting` |
| `git-ui/src/state/review.spec.ts` | kira-git-state `review_tests.rs` `a_slow_recheck_never_reverts_a_newer_base` |
| `git-ui/src/state/reviewFiles.spec.ts` | kira-git-state `review_tests.rs` `marks_are_sent_in_order_and_a_failure_is_kept` |
| `git-ui/src/state/viewState.spec.ts` | kira-git-state `view_state.rs` `a_blob_of_another_shape_is_dropped_whole` |
| `git-ui/src/state/working.spec.ts` | kira-git-state `working_tests.rs` `files_follow_the_selection` |
| `git-ui/src/vueComponentImports.spec.ts` | none: goes with the last `.vue` file of the package |
| `theme/src/components/ui/resizable/paneResizeMath.spec.ts` | kept: module stays for phone |
| `theme/src/format.spec.ts` | kira-i18n `tests/format_cases.rs` `format_functions_match_the_web` |
| `workbench/src/behaviour/asyncAction.spec.ts` | kept: module stays for phone |
| `workbench/src/behaviour/guardedDraft.spec.ts` | kira-core `behaviour/draft.rs` `a_dirty_draft_keeps_typed_work_and_a_conflict_is_named`, `an_edit_during_the_write_stays_dirty` |
| `workbench/src/behaviour/listNavigation.spec.ts` | kira-ui `list/keys.rs` `down_skips_disabled_and_stops_at_the_end`, `up_leaves_the_list_only_from_its_first_row` |
| `workbench/src/lib/opLogTree.spec.ts` | none |
| `workbench/src/lib/optionRank.spec.ts` | kira-ui `picker/rank.rs` `empty_query_leads_with_current_then_groups` |
| `workbench/src/shortcuts/shortcutsConflicts.spec.ts` | kept: module stays for phone |
| `workbench/src/state/agentActivityReducer.spec.ts` | kept: module stays for phone |
| `workbench/src/state/oplogHydrateRace.spec.ts` | kira-core `oplog.rs` `an_update_during_the_snapshot_wins_over_it`, `each_lane_trims_on_its_own`, `background_rows_hide_until_shown` |
| `workbench/src/state/oplogLanes.spec.ts` | kira-core `oplog.rs` `an_update_during_the_snapshot_wins_over_it`, `each_lane_trims_on_its_own`, `background_rows_hide_until_shown` |
| `workbench/src/state/oplogMarkRaw.spec.ts` | none: Vue reactivity |
| `workbench/src/state/orderedWrites.spec.ts` | kira-core `behaviour/ordered.rs` `chunks_typed_meanwhile_join_into_the_next_write`, `a_dropped_lane_discards_what_waits` |

## 3. Perf subjects (6.2)

| Web subject (`tests/perf`) | Bench subject (`kira-bench`) | Gap |
|---|---|---|
| `studio/grid-scroll` | `grid` | none |
| `studio/grid-axis-scroll` | `grid`, 61 and 200 columns: across and diagonal | held: `draw_p50_ms` <= 16 (worst 3.62), `draw_max_ms` <= 80 (6.93) |
| `studio/console-grid-scroll` | `grid` (same view) | none |
| `studio/documents-scroll`, `studio/documents-flick` | `gpui/lists.spec.ts` documents, 5000 | held: 456 px wheel steps (the web ladder's fastest; no momentum natively) p50 <= 16 (5.2), max <= 80 (7.1) |
| `studio/docker-scroll` | `gpui/lists.spec.ts` docker, 400 containers | held: p50 <= 16 (6.3), max <= 80 (6.7) |
| `studio/tree-scroll`, `tree-lists` | `gpui/lists.spec.ts` project tree 5000 tables, ADE files 5000 and 50000 | held: scroll p50 <= 16 (4.9), max <= 80 (9.2); tree expand p95 <= 50 (6.0); ADE files expand <= 139 and 244, the web's recorded times (7.6, 35.2) |
| `studio/http-response`, `studio/http-response-body` | `response-large` `block_ms` <= 50 | none |
| `studio/parse-callers` | none: web worker cost | dropped under the owner's delegation of 2026-12-26 (`open-items.md` A): the probe measures the web worker, which goes with the web UI; no feature is lost |
| `graph-scroll` | `graph-repo`, `graph-busy` | none |
| `review-window` | `diff-split`, `diff-unified`; `gpui/review.spec.ts` file list | held: boot <= 1124 (107), file open <= 955 (84), mark <= 287 (47), list scroll p50 <= 16 (9.2), max <= 80 (9.5), filter at 50,000 files <= 166 (59): the web's 316 less its 150 ms input pause. The web probe timed no comments |
| `ade-calls` | `gpui/ade.spec.ts` | held: calls at most the web's: board open 55 (55), task open 5 (4), task switch and back 5 (1), activity tab 3 (3) |
| `heap-ade-push` | `gpui/ade.spec.ts` push, 20 and 200 tasks | ported as the web probe is: prints, holds no time (78 and 104 ms p50; web main thread 30.6 and 40.6, settled 52.5 and 62.9). The test platform draws after every effect flush, so the figure counts several draws where a window draws once; no budget existed |
| `heap-ram` graph, repo-file, diff, terminal | `rss_mib` of `graph-*`, `editor-*`, `diff-*`, `terminal` | idle modes and ADE shapes: no bench limit |
| `heap-startup` | `start` `first_frame_ms` <= 450 | heap after reload has no meaning natively |
| `heap-tabs` | `growth` `survivors` 0, `rss_spread_pct` <= 5; grid, editor, diff, log, terminal, console, definition, document, stream and HTTP tabs (measured: 0 survivors, spread 0.34) | none |

`gpui/*.spec.ts` is `apps/kira-space/tests/perf/gpui`, run by `sh scripts/bench-gpui.sh ui`: the app in a release
`kira-testhost`, timed by the host (`busyMs`), fixtures shared with the web probes. Not `kira-bench`: a subject there
would need each fixture written a second time in Rust. Times in ms, measured with nothing compiling, load1 3.4 to 4.5;
`grid` load1 3.8 falling to 0.2. The port found two faults, both fixed: the review view filtered on every keystroke
(the web waits 150 ms), and built every file row on each draw.

Last web numbers, and the specs that did not finish: `docs/PERF.md` section 2.22.
