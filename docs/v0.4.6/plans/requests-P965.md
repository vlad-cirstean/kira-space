# P965 requests

One line each: need, wanted owner, blocked slice, status. Only the owner edits a frozen crate.

Sweep of the `kira-ui`, `kira-core`, `kira-shell`, `kira-api`, `kira-connect`, terminal and notes
lines: web `visual` beside GPUI `look` on the tree at `138da2a81b`. A line of another crate is left as
it was.

## L4 API and variables

- `kira-ui` `SuggestField`, `form_input`, `search_field`: data font and placeholder size and inset as the web's; placeholder of the matrix new-name and filter inputs draws 1.5 px smaller and 10 px right. Looks `*variables*`, `http-request-view`. Fixed (`77d6abe77e`): the variables pictures match.
- `kira-ui` `segmented`: the web's bordered group (`grpc-tls-toggle`, response Pretty/Raw). Looks `grpc-request-view`, `http-request-view`. Fixed (`b1380d5344`).
- `kira-ui` `FieldTable`: cells mark the bordered box where the web marks the inner textarea under `field-box`. Look `http-request-view`. Row height and
  data font fixed. Open: where the test mark sits, nothing visible.
- `kira-ui` radio control: the matrix environment activate is a 14 px radio on the web, a 22 px icon button here (`matrix-activate-*`). Fixed (`62f3c2d4e2`).
- L4 numbers: 16 states, 14612 values, 1270 differ, 51 accepted. Open largest: response diff editor, history rows,
  matrix env picker and column chips, request view root 3 px taller than web (shell).
  Fixed: history rows, env picker, column chips and root match. The diff editor's overview ruler stays
  (`kira-editor`).
- L4 pictures: all 16 states read. Further open differences, by owner:
  variables view target picker (caret before label, no border). The `kira-api` gRPC metadata pane and
  the compare-responses dialog match the web in the N3 eye check.
  Fixed: the target picker is bordered, caret after the label.

## L1 data

Look, 27 L1 states: 3147 to 2304 differing values, 196 accepted, 0 dead. Open:

- `kira-ui` filter and search boxes (`filter-*-input`, `document-search`, `document-sort`, `stream-filter-*`,
  `console-search-input`, `field-box`): the web names the inner input of a `field-box`, GPUI the bordered box.
  Open: a mark-name difference between the hosts, nothing drawn differs.
- `kira-data` definition tables: fixed column widths; the web's table sizes columns by content.
  **Fixed**: the shared table sizes columns by content.
- `kira-data` console result pane opens about 100 px higher, its result tab has no chip, find input has no
  search icon and clear button; a failed read gives the web's filter box a red border (`studio-tabs-hover`).
  **Fixed**: shares are the web's 2/5 and 3/5, result chip, find icon and clear, red border (read from code, not re-pictured).
- `kira-connect` privacy tab: review labels are muted with a 6 px gap on the web. Rule checkboxes use
  `field_label`. Fixed (`451a3291bf`, `17b5601a7c`): `connection-privacy-*` match.
- `kira-editor`: editor lines, suggest widget rows and kind icons, query ligature `<=`.
- `kira-ui`: tooltip opens below the trigger, the web's above (console run); `segmented` toggle has no border;
  disabled toolbar buttons report opacity 1. Tooltip fixed (`00051baf62`):
  it opens above where there is room. Border fixed (`b1380d5344`).
  Open: the reported opacity is a test mark; the buttons draw dimmed.
- Studio tabs multi-selected: the web run reads Meta as primary modifier (mac user agent), so its
  Control-click activates; GPUI on Linux selects. Not accepted: the state needs a modifier both hosts read
  alike. Open: a test harness
  limit, no difference to a user.
- Shell chrome and tree rows in page dumps: shell. Fixed (M2 shell work). The sidebar
  Repositories and Review switch sat about 6 px higher: **Fixed** (`kira-git`).

## L5 operations and special windows

Read by eye: all 18 L5 states. Look now: 867 paired nodes, 22657 values, 869 differ, 2026 accepted,
0 missing. Fixed: uppercase titles, data fonts, log box and line toggles, endpoint picker, section
counts, operations dock and detail, proof tabs, frame, header and grid, files mode toggle.

Open:

- Restore dialog (`restore-*`): row heights, y places, "Not restored" row width. Shell closure. **Fixed** (see M2).
- Shell chrome in page dumps (window, title bar, status bar, panes, module start view). Shell closure. Fixed (M2 shell work;
  module start `d536fd77c8`).
- `kira-data` proof window: no "Save screenshots" button. **Fixed**: `proof/shot` draws from the step's data and adds the title bar button and menu.
- Compose group rows: `uniform_list` has one row height, so they are 44 px where the web's are 28 px. **Fixed**: the panel list takes per-row heights.
- Engine brand mark: the approvals list does not draw it (shell's). Fixed (`0349829527`).
- Title band, start view, status bar and pane radius differences in these page dumps: shell. Fixed (M2 shell work).

## L2 git

Read by eye: git graph, graph with detail, refs popover, repo settings dialog, row menu, stash
dialog, repo rows, repo tabs, repo row menu, uncommitted review, split diff, inline diff, file with
blame, compare. Look at last run: 14 states, 374 paired nodes, 8574 values, 958 differ, 60 accepted.

### kira-ui (L6 / writer 1)

- `picker/popover.rs`: trigger lacks border, branch icon, caret, 12px text; popover keeps a fixed
  height instead of fitting its rows. **Fixed** (`5e709a3cf1`, `ad45d3b841`,
  `5db73c192b`).
- `forms/choice.rs`: `toggle_button` always prints its label. Web review list-mode and diff-mode
  toggles are icon only with a hidden label; need an icon-only option. **Fixed** (`20ab52a73e`).
- `forms/choice.rs`: recording builds draw the `-option-N` marks over the select, so the value looks
  doubled. Hide them. **Fixed** (`67fdba605a`, `54554927a2`).
- `forms/input.rs`, `number_stepper`: textarea padding cuts the second line; the stepper shows no
  value and draws `- +` where web has spin arrows. **Fixed** (`564cb8c4aa`,
  `c79e0efbb9`).

- Section headings (settings legends, picker sections): web is uppercase by CSS. Need a text
  transform that keeps the mark's text. **Fixed** (`51ef69f9ec`).
- `tree/row.rs`: a leaf always keeps the twisty column. Worktree rows need none (text 18px right). **Fixed**: worktree rows align as the web's.
- Module start (all modules): web title is `text-kira-xl`, icon 24px; `empty_state` draws smaller. **Fixed** (`d536fd77c8`).

### kira-shell (L6)

- Git graph tab: web is pinned and icon only; GPUI prints the title, and on file tabs keeps wider
  chrome. Tab underline, status bar height and head bottom borders differ. Fixed (`16de65d2b6`), with no connection
  colour on a pinned tab.

### kira-editor (L1)

- Diff: no hatched filler for lines missing on one side; added and removed colours and markers
  differ.
- File view: inline blame after the cursor line draws nothing, though the `editor-blame` mark is
  there.

### kira-review, kira-git follow-ups (parity, not look)

- Review diff has no comment gutter or thread layer: `review diff gutter and open thread` cannot
  finish on GPUI (its `ade-v2-review` gutter specs are already pending). **Fixed**; its spec passes on GPUI.
- Detail pane starts closed and has no narrow-width collapse; web starts open when wide
  (`repo tabs` state). Its empty state is a plain line, web centres icon and text. Opening it by
  default needs Escape to close it with nothing focused (web listens on the window): the graph
  specs' close helper fails otherwise, also with the graph focused on first draw. **Fixed**; its spec passes on GPUI.
- A restored review diff tab shows no Alert with Retry when `review.resolveBase` fails
  (`ui-leftovers` pending case). **Fixed**; its spec passes on GPUI.
- `color-rails` swatch case asserts `toHaveClass`, which a mark cannot answer; its other case
  needs ADE mocks on GPUI. **Fixed**; its spec passes on GPUI.

### Not mine, seen in L2 specs

- `approvals: header band and target chip` passes after the merge; `proof: window title band` too.
  Only the gutter spec above still fails.

## M6 git and review

Raw sizes the git and review screens still hold. Each needs a named value or a component in
`kira-ui`; none matches a scale step by meaning. **Fixed**, all of the lines below: each length is named in `scale.rs`, and `.normal()` resets a weight.

- Ref badge: 3px side pad (`badges.rs`), and its 190px label cap (`MAX_LABEL`).
- Current-branch dot, 10px wide (`refs_popover.rs`).
- Repository settings stepper, 128px (`repo_settings.rs`).
- Remote progress line, 260px cap (`toolbar.rs`); branch picker width 384px (same file).
- Search panel width 480px (`search_box.rs`). Commit head row 44px (`review_commits.rs`).
- 160px cap on a scrolling path list (`prompts.rs`, `review/removed.rs`).
- Line-number columns, 40px (`files/search.rs`) and 32px (`review/removed.rs`); indent under a
  file row, `S3` plus `ICON_BOX` (`files/search.rs`).
- Review header cap 256px (`review/mod.rs`); submit note field 96px floor (`review/submit.rs`).
- Share-of-pane heights and widths: 0.7, 0.2 (`detail_pane.rs`), 0.4 (`review_files_pane.rs`,
  `review/panes.rs`), 5/12 (`repo_rows.rs`).
- A normal font weight on `KiraStyle`: the short sha button resets the button's weight
  (`detail_pane.rs`).

## Editor and diff benches (P965 performance items)

Same machine, Xvfb, release, three runs, median. Before is the chapter tip `8d8b84133a`.

| Bench | Before | After | Limit |
|---|---|---|---|
| `editor-large` find key, `dispatch_ms` | 28.8 (runs 49.7, 28.8, 28.7) | 7.8 | 50 |
| `editor-large` settled / RSS / type one | 1297 ms / 444 MiB / 3.2 ms | 1279 ms / 444 MiB / 3.4 ms | 2990 / 565 / 4 |
| `editor-small` settled / RSS | 190 ms / 203 MiB | not rerun | 560 / 265 |
| `diff-split` settled / RSS | 6322 ms / 980 MiB | 6396 ms / 980 MiB | 7700 / none |
| `diff-unified` settled / RSS | 6114 ms / 970 MiB | not rerun | 9100 / none |

- The 90 ms find key did not reproduce on the tip. Fix anyway: only matches near the view and the current one are decorated.
- Diff 5 MB memory ~970 MiB: open, owner decision. No limit exists in `limits.json`. `prepare` frees its patch and comparison; the lines, highlight spans and rows that stay are held by vendored `gpui-component` `DiffState`, outside `kira-editor`. Share per part not measured. A cut needs a change in the vendored library, or no highlighting above a size (a behaviour change).
- Terminal, log and start are within limits. Graph and idle belong to B1, not run here.
- `grid` same-cost rule (456 px per frame, 100k 6.90 ms against 1M 8.15 ms): noise, not `kira-grid`. Rerun on tip `a6640f9ff6`, `draw_p50_ms` per run, other writers active (load 0.3 to 3.2). 100k: 6.49, 7.75, 7.66, 7.22, 7.35, median 7.35. 1M: 6.88, 10.26, 7.43, 7.42, median 7.43. Medians differ by 0.08 ms. One size alone spreads 1.26 ms (100k) and 3.38 ms (1M), more than the 1 ms allowed. The case draws the same rows at both sizes: 660 frames reach about row 10,700, and column widths come from the first rows. Limit unchanged; a failure on a loaded machine needs a rerun.

## P965 Part 2 M3 (`kira-api`, `kira-connect`)

- `kira-ui` `FormCheckbox`: a muted label at body size and medium weight with a 6 px gap (masking rule options, look
  `connection-privacy-tab`). `secondary()` is 11 px regular, so it was not used. Fixed (`965289dbb1`): `field_label`.
- `kira-ui` `scale.rs`: no value for `w-30` (120: connection form port and timeout fields, MCP tab, paste panel), `w-48`
  (192: variables filter), `max-h-40` (160: compare headers), `max-h-50` (200: project
  error), `max-h-56` (224: filter lists), `max-h-105` (420: import dialog), `h-60` (240: raw exchange), `w-105` (420:
  start view), `min-w-16`, `w-36` of the variable popover. Fixed
  (`8fb3bad319`, `ca07312511`, `adc7d07d05`): `scale.rs` names them.

## M4 operations and Markdown

`kira-ops` share 42.7 to 76.9 % (90.1 % without layout-only), own look 72 to 39. Raw values 0 in both crates.
Web compare, 17 operations, proof and Docker states: 1020 to 1022 differ, both the accepted new
`docker-detail-header` mark.

- `kira-ui` edited by M4, additive: named lengths in `scale.rs`, `Width::W48`.
- Smart badge now draws as the web's `SmartBadge` (13 px, info colour). Script dialog fields use
  `kira-ui` `field` (muted medium label). No look state draws either. Script dialog compared by eye
  (temporary states, every tab). `kira-ops` `file_dialog`, fixed:
  - Script tab: environment select right with a chevron (`picker_trigger`, moved to `kira-ui`); command box 8 rows.
    It stays about 13 px shorter than web: the web's relaxed line height.
  - Folder tab: path chip with a folder icon (`path_chip`); mode toggle framed.
  - Schedule tab: tinted card, web gaps, narrow timeout with "30m" placeholder.
  - Tab row level with web (the dialog's `tab_strip`).
  - YAML tab: secrets heading uppercase subtle, secret name in the data font.
  - Parameters and MCP tabs, found by the same compare: card per parameter, token, placeholders; description box
    height, narrow timeout.
- Repo config form about 65 px shorter than web: fixed. Sections S6 apart, legend straight over its first field,
  framed Command/Script toggle. Field positions within 10 px.
- Docker log toolbar: left within 4 px of the web, the sum of whole-pixel text widths. Operations
  filter: no differing box left in its states. Markdown table: text within 2 px.
- `automations-script-body.spec.ts` "the command field suggests": fixed. A multi-line grouped field drew its textarea
  one line high inside a taller box, so a click below the text missed it and typed keys went to the dialog. The wrapper
  in `kira-ui` `forms/input.rs` now stretches the editor.
- `copy-coverage-git.spec.ts` branch picker (`stash@{0}`) and `copy-coverage.spec.ts` documents toolbar (`FILTER`,
  `SORT`): pass on GPUI. The stash ref is data text; the prefixes come from the catalog.

## M2 shell and app

- `kira-ui` additive edits made by M2: `scale.rs` named shell and window lengths and `Space::S0`; `KiraStyle::semibold`; `toned`, `data_text` with gallery entries. Done.
- `kira-ui` `tab_strip`: pinned icon-only tab, underline and file tab chrome as the web's. Fixed (`16de65d2b6` for the pinned tint).
- `kira-shell`: share 75.5 % (93.0 % without layout-only), from 63.8 %. Target 75 % met. Done.
- `kira-ui` additive edits of the share move: `layout.rs` `ruled`, `title_band`, `data_line`; `inked_medium`, `inked_semibold`; table `compact`, `ruled`, `row_height`, `gutter`, `column_heads`; toolbar `Footer`, `WindowFooter`; banded section heading; icon `ink`; `checkbox-label` mark. Done.
- `kira-shell`, `kira-core` restore dialog row heights and "Not restored" row width; title bar; module start view; status bar metric cell widths and text size. Done.
- `kira-ui` dialog header line heights: no difference. The web snapshot `runs-restore-dialog` has a 57px
  header (lines 21 and 18), as GPUI draws it. No change.

## M5 data screens

- `kira-ui` `find_bar`: the web's input has a search icon and a clear button, is narrower, and the
  host's note sits before the counter (`console--console-find`). **Fixed**.
- `kira-ui` `SuggestField`: an error border for the filter box of a failed read
  (`studio-tabs-hover`). **Fixed**.
- `kira-editor` look, not done by M5: suggest widget rows and kind icons, query ligature `<=`, diff
  hatched filler and added or removed colours and markers, inline blame. Open.
- `kira-data` S3 object pane has no download button; the web's has one. Feature gap, not look. **Fixed**: toolbar button and context menu.
- `kira-data`: share 70.4 % (91.3 % without layout-only; shared 304, layout only 99, own look 29),
  target 75 % not reached. The definition tables and the referenced-row preview use the shared
  `table`. What is left is mostly layout boxes with no look (view roots, fill and width wrappers),
  which no shared component replaces, and the virtual-list rows of the key, stream and document
  panes (own gutters, resize grips, multi-line heights), which `table_line` cannot draw without a
  look change. Also open: the console result chip (no `kira-ui` chip with a close button). Open. Open for the chip: no shared closable chip.

## P965p2 M review

The share counter now sees `h_flex`, `v_flex`, `medium`, `semibold` and calls a method of the same name
used to hide. `own/kira-shell` is back within its baseline. Done.

- `gpui-card` now also sees `row`, `column` and `radius` boxes. Within baseline, still hand-built:
  `kira-connect/src/engines.rs` engine tile (selectable card), `kira-ui` `tab_strip` tab. Engine tile fixed (`e78c5abcd6`). Open:
  Fixed: the tab is built on `chip`.
- `kira-shell`: `spacer()` with children is a content box; use `grow()` (layout in the share count). Sites in
  `approvals/{exec_card,kinds,panels}.rs`, `config_sync/review.rs`, `host_indicator.rs`,
  `operations/detail.rs`, `running_ops.rs`, `settings/{agent,cli_tools,config_sync,hosts,llm,mcp_kept,mod}.rs`,
  `status.rs`. Fixed (`a65a2bab71`): the two
  `spacer()` calls left in these files hold no child.

## M4 follow-up: Docker tables and panel rows

`kira-ops` share 72.8 to 76.9 % (90.7 to 94.0 % without layout-only), own look 37 to 24, by the counter
at push time. `quiet.rs` gains `sized` and `toned_icon`, `Cell` gains `medium`. The disk table landed first
from the review fixer.

- Container table uses `table_head` and `table_line` over the same virtual list; disk table uses `table`,
  its volume list `section_heading`. Panel rows use `row_box` (web `rowVariants` twin, adds the row hover).
  Changed look, each toward the web: table head row, cell padding, right-aligned CPU and memory, ports in
  the data font, row hover.
- Engine overview has no look state: read by one picture, no web compare.

## Eye check

Web and GPUI picture pairs read by eye, both sides built at `c95e9d89b3`. Numbers are web px, GPUI
against web. Git and review screens skipped. Likely file is from a code read where the cause is named,
else a guess. Paths are under `apps/kira-space-gpui/crates/`. Each line is Open unless it ends in Fixed or Rejected.

High:

- `docker-restore-dialog` (engine overview behind it): CPU and Memory cards lack the chart box. Web
  `StatsSparkline` paints `bg-field rounded`; `sparkline` paints nothing under 2 samples.
  `kira-ops/src/docker/common.rs`.
  Fixed.
- `docker-restore-dialog`: DISK card has no refresh button before the first measure; web always shows
  it. `measured_section` adds it only `if has_data`. `kira-ops/src/docker/common.rs`.
  Fixed.
- `docker-restore-dialog`: container table rows 44 px, web 30. `kira-ops/src/docker/overview.rs`.
  Fixed.
- `docker-restore-dialog`: every container row shows logs and stop or start buttons; web shows them
  on hover or focus only (`rowActions`). `kira-ops/src/docker/overview.rs` `container_line`.
  Fixed.
- `connection-privacy-*`: footer Duplicate, Delete, Test connection sit right, beside Discard; web puts
  them left. The `flex_1` spacer is wrapped in a `div` that does not grow. `kira-connect/src/file_form.rs`.
  Fixed.
- `schema-dialog`: intro is large body text under the header; web has small subtitle text in the
  header. `pg_dump --schema-only`, `SHOW CREATE TABLE`, `.schema` and the connection name lose the data
  font. Footer note is bright, web muted. `kira-data/src/console/schema_dialog.rs` (changed after the
  pictures, recheck size).
  Fixed.
- `schema-dialog`, Docker and automations restore banners: info alert body text is blue; web grey.
  `kira-ui/src/controls/surface.rs` `alert`. `http-response-headers` banner is blue on both.
  Fixed at the three call sites. Rejected for `alert`: web draws a direct `AlertDescription` of an info
  alert blue, and grey only for text nested in it.

Medium:

- `api-environment-select`, `request-variables`: unresolved `{{missing_key}}` has no wavy underline.
  `kira-ui/src/forms/suggest.rs`.
  Fixed.
- Same states: the `Params` count is plain text; web draws a round count chip. `kira-ui` tabs.
  Fixed, in every toggle group count.
- `http-response-headers`: "Viewing the response" banner is inset and rounded, `Close` sits outside
  it; web banner spans the pane with `Close` inside. `kira-api` response pane.
  Fixed, with the HTTP and gRPC error and note banners, strips on web too.
- `grpc-request-view`, `grpc-response-metadata`, `http-request-view-at-rest`: tab shows an unsaved dot;
  web shows none. `kira-ui` tab strip drew a dot for any dirty tab; web `TabStrip.vue` draws only a kind's
  `badge`. Fixed: the strip draws none. File tabs keep their `circle-filled` badge, as the web. `data-dirty` stays.
- `docker-restore-dialog`: the four stat cards have unequal heights (about 95, 108, 122); web all 116.
  `kira-ops/src/docker/overview.rs` `cards`.
  Fixed. A recheck found the cards 6 px taller than the web's and the resource rows inset; both fixed.
- `docker-restore-dialog`: engine version chip and endpoint picker sit after the title; web puts them
  right, beside the actions. `kira-ops/src/docker/overview.rs` `header`.
  Fixed.
- `approvals-toast`: one 36 px line with a faint box; web is a 60 px raised card with the expiry on a
  second line. `kira-shell` approvals toast. Fixed.
- `agent-usage-tip`: usage popover opens about 125 px right of the web's. `kira-shell/src/agent_usage.rs`. Fixed.
- `approvals-dialog`, `approvals-exec-review-curl`: code and result blocks have 16 px more left pad and
  indent guides; web has neither. `kira-shell/src/approvals/`. Fixed.
- `approvals-exec-*`, `approvals-api-input`: variable name chip is grey, web blue tint; `Request`
  heading is mixed case, web uppercase (`approvals-review-resized-row`). `kira-shell/src/approvals/`. Fixed.
- `approvals-exec-kubectl-select`: label column indented 28 px. Same folder. Fixed.
- `http-response-diff`: `After` column starts 32 px left of the web's. `kira-api/src/http/compare.rs`.
  Fixed: value columns share the width by content, as the web table does.

Low:

- `docker-restore-dialog`, `runs-restore-dialog`: "Not restored" items not indented under the heading
  (12 px). Known, `kira-core/src/restore/dialog.rs`. Checked: indented as the web, no change.
- `approvals-api-input`, `approvals-exec-curl-kept`: header and variable rows tighter (21 px, web 24),
  6 px name to value gap, web 12. `Review result` label heavier. Fixed.
- `http-response-headers`, `http-response-history`: filter box inset 4 px; web runs edge to edge.
  Fixed.
- JSON `true` and `false` are blue, web orange (response body, diff, approval result). `kira-editor`.
  Fixed, `null` with them.
- `new-connection-dialog`: name input 8 px lower under its label. `kira-connect/src/new_dialog.rs`.
  Fixed: every field label has no leading, as web.
- `request-variables`: popover 10 px left; focused value input has no focus border.
  Fixed: the first missing value takes focus. The offset followed from the plain `Params` count.
- `settings-advanced`: description line height 18 px, web 15; stepper text inset 16 px, web 8;
  `Send test notification` not indented under its label. `kira-shell/src/settings/`. Fixed. A recheck found
  the text still 16 px in and the spin arrows 19 px from the edge (web 6); both fixed in
  `kira-ui/src/forms/input.rs`.

Seen in passing on ADE (not in this check's list, not read in full): `agent-usage*` plan list lacks
the red and yellow CI dots on PR icons and the branch tree lines; task detail lacks the `Archive`
label, title wraps to a second line, section headings are not uppercase, ticket card spans the pane.
The dots and the label are High. `kira-ade`, `kira-ade-task`. Fixed (see ADE below).

No differing item seen: `operations-list`, `operations-detail`, `operations-connection-chips`,
`docker-container`, `docker-images`, `docker-logs`, `runs-panel`, `run-dialog` (row focus outline
only), `automations-script-rows`, `grpc` metadata pane, `variables-matrix`, `variables-matrix-narrow`.

Not covered:

- No look state draws the Docker disk table with data, container CPU and memory usage bars, a field
  error on the listed screens, or the script dialog fields.
- `connection-privacy-review`: the web picture is not scrolled to the review list, so the list has no
  web reference.

### Data browser, grid, editor and console

Second pass, both sides built at `27fad5598e`: 21 states, 2549 paired nodes, 1731 values differ, 190 accepted.
Severity, paths and units as above. All Open.

High:

- `console`, `console-completion`, `console-error`, `console-find`: the console tab is grey; web tints it with
  the connection colour, as data tabs are tinted here. The colour marks which server a query runs on.
  `ConsoleKind` has no `rail_colour`, so the trait's `None` applies. Fix: implement it with
  `view::rail_colour`. `kira-data/src/console/view.rs`. **Fixed**; `console.spec.ts` asserts `data-color`.

Medium:

- `console-find`, `data-grid-cell-editor`, `stream-view`, console result tab: icon buttons are 39 px wide, web
  22 (result close 16), so headers and find options spread apart. `find_button`, the cell editor's `button`,
  the result close and the calendar button set no `ButtonSize::KiraIcon`. `kira-ui/src/panel/frames.rs`,
  `kira-data/src/celleditor/view.rs`, `kira-data/src/console/view/results.rs`,
  `kira-data/src/stream/filter.rs`. **Fixed**; result close is `ButtonSize::Inline` (no 16 px size).
- Toolbar order differs from the web's. Grid: search sits before add and delete, web after
  (`kira-data/src/grid/tools.rs`). Documents: add sits first, web before search
  (`kira-data/src/documents/tools.rs`). Stream: add sits before the page sizes, web after
  (`kira-data/src/stream/tools.rs`). Console: search sits before Saved queries, web after
  (`kira-data/src/console/view.rs`). **Fixed**.
- `stream-view`: `Offset` and `Since` are labels outside their fields, in the UI font; web draws them as a
  prefix inside the field, in the data font. `Since` field 200 px, web 105. `kira-data/src/stream/filter.rs`. **Fixed**; both boxes 160 px (web `w-40`, the 105 is the input beside the prefix).
- `console-completion`: popup about 120 px wide, web 430; rows 28 px, web 18; no kind icons. The highlight
  colours the first three letters of each row (`SER`, `SMA`), web the letters that match `sel`. The library's
  default is `highlight_prefix`; set a highlighter from `kira-editor/src/view.rs`
  (`vendor/gpui-component/src/input/popovers/completion_menu.rs`). Kind icons and row size already listed
  under M5. Highlight **fixed** (`highlight_characters`); width, row height and icons stay under M5.
- `console`, `definition-source`: syntax colours differ. Web colours brackets gold, `sum` magenta and `*`,
  `=` and `NOT NULL` grey; GPUI draws brackets and some names white. `kira-editor/src/highlight.rs`,
  `kira-ui/src/theme.rs`. **Skipped**, needs a decision: see request below.
- `definition-structure`, `definition-source`, `browse-redis-key`, `browse-s3-object`: tab icon differs.
  Definition: web `file-code`, GPUI `code` (`kira-data/src/definition.rs`). Browse: web `list-tree`, GPUI the
  node's icon (`kira-data/src/browse.rs`). **Fixed**.
- `studio-tabs-hover`, `studio-tabs` (failed read): the `Read-write` badge is gone and search and add are
  disabled; web keeps the badge and both enabled. The badge needs loaded rows, the buttons a page.
  `kira-data/src/grid/tools.rs`. **Fixed**; the badge also no longer asks for a primary key, as the web's does not.
- Still seen, listed under M5: find bar input 641 px with no search icon or clear button and the note after
  the counter; definition table column widths; no S3 download button; no red filter border on a failed read. All **Fixed**.

Low:

- `browse-redis-key`, `browse-s3-object`: the selected key row is dimmer (`#27272c`, web `#36363c`); the
  selected completion row too. `kira-data/src/browse.rs`. Open: drawn by the shared tree row; fill not re-measured.
- `data-grid-cell-editor`: the selected cell has a white outline; web only fills it. `kira-grid`. Open: `kira-grid`, outside this pass.
- `data-grid*`: `order_id` and `product_id` show in full; web cuts them to `order_…`. `kira-grid`. Open: `kira-grid`, outside this pass.
- `data-grid*`: `Clear` is disabled with empty filter and sort; web draws it enabled.
  `kira-data/src/grid/tools.rs`. **Fixed**.
- `data-grid*`, `document-view`: the page field has no spin arrows (`number_stepper`, listed under L2). Open: the web arrows are native; a GPUI stepper needs page-jump handling.
- `stream-view`: cut cells end in `…`; web clips them. **Fixed**.
- `workbench-shell`: the first-run block is centred in the pane; web pins it to the top, though its `Empty`
  asks for centring. Owner decides which to keep. `kira-connect/src/start.rs`. Fixed
  (`d536fd77c8`): pinned to the top, as the web draws it.
- `http-request-view-at-rest`: unsaved dot and blue `true`, both listed above. Fixed.

Not covered:

- No look state read here draws: pending edits or a staged row, a truncated or large result, explain plans,
  Mongo or Redis consoles, non-hash Redis keys, SQS, the document editor, the file or diff editor, context
  menus. Settings screens were not re-read. `shortcut-tooltip-console-run` was not run.
- Web editor text uses another monospace face than GPUI's; glyph shapes were not compared.

### Git, review window, ADE, terminal and notes

Paths under `apps/kira-space-gpui/crates/`. States named `eye:` came from temporary, uncommitted capture
specs; `states.ts` does not list them. ADE lines are recorded for another session.

#### Review window

High:

- `eye:review-window-files`: "changed since review" is absent. Web shows amber "1 changed since review" in
  the Committed header and an amber `moved.ts` with a dot; GPUI shows neither.
  `kira-git/src/review_files_pane.rs`. Fix: draw the section count and the row attention state.
  Fixed: a native bug, not the fixture. Count moved into the Committed header; changed rows are amber with a dot.
- `eye:review-window-files`, `task-tint-review`: the left toolbar overflows. Toggles print their labels, the
  tree toggle clips to "Tre", the list toggle is off screen. Web uses icon-only bordered groups.
  `kira-git/src/review_files_pane.rs` (known `toggle_button` cause, L2). Fix: icon-only toggles.
  Fixed: diff, list and pane switchers are icon-only groups; a spec keeps them inside the pane.

Medium:

- `eye:review-window-files`: "Never reviewed, showing the full range diff" is absent, and "Since review" is
  selected. `kira-git/src/review_files_pane.rs`. **Fixed**: the line shows for a file with no snapshot, default mode as the web (read from code).
- Branch header cuts names to `fea…` and `..` while the summary stays full; web cuts the summary instead.
  Branch names use the UI font, web uses mono (title bar too). `kira-git/src/review.rs`. **Fixed**.
- `ade-review*`: panes are flush with thick grey dividers; web draws rounded cards with 6px gaps.
  `kira-review-window/src/review/panes.rs`. **Fixed**.
- `review-diff-gutter`: thread body text is about 14px on 22px lines (web 12 on 18); `Change` and `Open`
  chips are boxed. `kira-review/src/review/thread.rs`. **Fixed**.
- `review-uncommitted-only`: left pane text has no side padding (about 5px) and is larger than web's.
  `kira-git/src/review_working.rs`. **Fixed**.
- `eye:review-comments`: comment body indent 9px (web 24), `L10` refs blue (web grey mono), file path not
  mono and dimmer. `kira-git/src/review_comments_pane.rs`. **Fixed**.

Low:

- Collapsed rows say "96 unchanged lines" (web "95 hidden lines") and web also keeps line 1 as context. No
  hatched filler beside the thread. Previous and next change arrows are enabled; web disables them.
  `kira-review`. Arrows **Fixed**; context line, wording and hatch stay open: `kira-editor` diff.
- The diff tab strip has a `+` button; web has none. Title bar `Files` uses another icon.
  `kira-review-window/src/review/header.rs`, `panes.rs`. **Fixed**.
- `task-tint-review`: the Committed header has no commit icon. `kira-git/src/review_files_pane.rs`. **Fixed**.

#### Git

Graph, detail pane, row menu, stash, split and inline diff, blame, compare and uncommitted detail match
closely.

Medium:

- `eye:git-search`: the input spans the pane (about 730px, web 228) and draws a second inner box; the branch
  picker filter has the same double box. `kira-git/src/search_box.rs`. Fix: cap the width, drop one border.
  Fixed: width capped at 200 px; `SearchField` draws no inner border.
- `eye:git-search`: matches are not highlighted in commit subjects; web marks them amber.
  `kira-git/src/columns.rs`, `kira-graph/src/paint.rs`.
  Fixed in `kira-git/src/list.rs`, which draws the subject.
- `eye:git-uncommitted`: the selected uncommitted strip has no highlight. `kira-git/src/local_pane.rs`
  (`uncommitted_strip`).
  Fixed: the web strip has no selected state, only the row hover fill; GPUI now has it (`row_hover`).
- `git-repo-settings-dialog`, `git-stash-dialog`: checkbox labels are bright semibold (web muted regular,
  same as the privacy tab line above); `-u` and `--keep-index` are not mono; the settings textarea is not in
  the data font; section spacing differs. `kira-ui` checkbox, `kira-git/src/repo_settings.rs`,
  `stash_dialog.rs`.
  Fixed: `FormCheckbox::field_label` (web is muted medium, not regular), mono flags, data-font textarea,
  `FieldSet` spacing. The privacy tab line is still open.

Low:

- Branch trigger text is 14px (web 12) and about 13px wider; "Search message bodies" is centred (web left);
  the Both, Commits, Refs group has no border; detail pane adds a divider line. **Fixed**.
- Tree chevrons, folder icons and row-menu icons are larger. `kira-ui`. `kira-ui` tree rows and the row menu
  match. **Fixed**: the commit file tree (`kira-review` `tree.rs`) draws 13 px icons.
- Inactive file tabs keep `×`; web shows it on active or hover. `kira-ui` `tab_strip`. **Fixed**.
- Loading footer lacks the double-chevron icon; compare file label sits 9px further right; split diff lacks
  the trailing empty line and the overview ruler. `kira-git`, `kira-review`. Footer icon **Fixed**; compare label, trailing line and overview ruler open, not re-measured.
- Sidebar Repositories and Review switch differs in spacing and fill. **Fixed** the height: the header is the web's one-bar `PanelHeader`. Fill not re-compared.
- Still seen: picker trigger without border, 12px text, fixed popover height (L2). **Fixed** (`5e709a3cf1`,
  `ad45d3b841`).

#### Terminal

Colours, bold, italic, underline, inverse, backgrounds, box drawing and link text match.

Low:

- `eye:terminal-window`: cell width about 7.0px, web 7.23px. `kira-terminal/src/view.rs`.
  Open, owner decision: cells are floored to whole device pixels so block glyphs join without seams.
- GPUI draws a solid block cursor; the web picture has none. The capture may hide it, so not concluded. Fixed (`849e59057c`): a terminal
  without the keyboard draws the outline, as xterm did. Open: no blink while focused (a timer repaint at rest;
  owner decision).

#### ADE

High:

- Task header wraps: chips take their own line, the title moves below, and the "CI running" and "PR awaiting
  merge" chips are missing or clipped. `kira-ade/src/header.rs`, `kira-ade-task/src/lib.rs`.
  Fixed.
- `eye:ade-note-composer`: plain editor with a line number and a "Preview" button; web has a rich editor,
  "Notes" toolbar and "Write notes" placeholder. `kira-ade/src/activity.rs`, `draft_editor.rs`. The Add
  popover notes field lacks the toolbar too.
  Left: GPUI has no rich-text editor; toolbar and placeholder need a new editor component.
- `eye:ade-add-popover`: opens far right (x about 849, width 286; web 417 and 478), stacks labels, clips
  the repositories placeholder and helper text. `kira-ade/src/plan/add.rs`. Fix: anchor under the input,
  web width, label column.
  Fixed.
- `plan-day-bars`, `plan-weekend-band`: Saturday and Sunday have no hatched band. `kira-ade/src/plan.rs`
  (`band`).
  Fixed.
- `eye:ade-archived`: notes show an edit pencil; web is read-only with copy only.
  `kira-ade/src/archived.rs`, `activity.rs`.
  Fixed.

Medium:

- `eye:ade-archived`: no task colour header band; "Notes and proof" sits above Links, not above the notes;
  date field reads "YYYY-MM-DD", web shows a filled date. `kira-ade/src/archived.rs`.
  Fixed; `Archived` chip sits on the title line. The date text is the empty field's placeholder; web's native input
  shows today there.
- `ade-link-target`: popover has the same position and width fault; the result row lacks "Open".
  `kira-ade/src/plan/add_link.rs`.
  Fixed: title, state over number, one row.
- Links: extra help line "Enter opens the link in the browser. Space shows its details."; grid order and
  wrapping differ from web's columns (Tickets second, second PR block, Chat, Design and Other drop below);
  single cards span the pane. `kira-ade/src/links.rs`.
  Help line and card width Fixed. Left, column order: web CSS columns split one category's boxes across columns;
  GPUI balances whole categories, as specs read each as one `ade-links-section` element.
- `links-wide-details-10pr`: `Merged`, `Open`, `Pushed`, `Deployed` are all white; web colours them.
  `kira-ade/src/links.rs`. Fix: tone the state label.
  Fixed.
- Panes: no rounded card background on the detail pane or Later list; a divider line and a darker fill
  instead. Note bodies add a darker inner box. `kira-ade/src/panel.rs`.
  Fixed: a flush `Markdown` paints no ground.
- Task cards: status is a small filled dot, web a ring; stopped session is a square, web a dot; repeat rows
  take the task colour (web neutral). `kira-ade/src/plan/card.rs`, `status.rs`.
  Fixed.
- `ade-later-shelf`: title cuts to "Header…", the row adds a "No git tracking" chip, and the selected row
  has no outline. `kira-ade/src/plan/later.rs`.
  Title and chip Fixed. Left, selected outline: the row's `list_row` move is on an unlanded branch awaiting the user.
- `plan-branch-tip`, `ade-branch-tip`: popover text 14px (web 12), so much taller; branch, repo, base and
  status are not chips. `kira-ade/src/plan/tip.rs`.
  Fixed.
- Estimate and script switches have no border; estimate has no spin control; "Add repository…" is 14px
  (web 12). `kira-ade/src/panel.rs`.
  Borders and size Fixed. Left, spin control: web's is the browser's own number input.
- `ade-sessions-menu`: rows always show `…` (web on hover), use the UI font (web mono), menu 10px left.
  `kira-ade/src/sessions_menu.rs`. Sessions tab labels also use the UI font. `sessions.rs`.
  Fixed; the first row is highlighted on open, as web.
- `eye:ade-agents-context`, `eye:ade-agents-settings`: editor spans the window (web caps near 896px); byte
  count "32768" (web "32,768"); heading not highlighted; Discard unbordered; section headings not uppercase
  or muted; taller lines cut content; `gh-token` not mono; Delete not red; URL not underlined; `mcp.json` box
  outlined, not filled. `kira-ade/src/agents.rs`, `main_agents.rs`.
  Fixed, but left: `Secrets` heading case, `gh-token` font and Delete colour are drawn by `kira-core`
  (`view/config_secrets`), another session's crate.
- `ade-repos-page`: header buttons print "Hide from Git panel" and "Remove from Kira Space" (web icons);
  paths lack `/tmp/`; values not mono; selected row has no outline. `kira-ade/src/repos.rs`.
  Buttons, parent path and mono values Fixed. Row outline in progress on `stream/p965-ade2` (row moves to `list_row`).
- `eye:ade-setup-log`: log panel about 200px tall (web 95), mostly empty. `kira-ade/src/setup.rs`.
  Fixed: the log takes its lines' height up to 160px.
- `eye:task-files`: no rounded card or margins; larger tree icons; extra fold chevron on line 1; markdown
  heading not coloured; Source and Reading unbordered. `kira-review-window/src/files/`.
  Card, margins and heading colour Fixed. Left: fold chevron and Source/Reading border are `kira-review`'s
  `FileView` (another session); tree icon size belongs to the shared `tree` every panel uses.

Still seen, listed above: CI dots, branch tree lines, `Archive` label, sentence-case section headings.
Fixed, `Notes and proof` and `Worktree setup` included; `Secrets` is left as above.

In progress elsewhere, not changed here: `stream/p965-ade2` (parent chip, ADE dialogs' Mod+Enter, shape check hits,
`tags_input` double border, hand rows) and `stream/p965-parity2` (board toolbar refresh position, PR line spacing,
top bar height, `New playbook` clipping, worktree name truncation, Later title indent).

#### Coverage

"Wireframe": no wireframe view exists in the frontend, packages or GPUI crates.

Viewed in pairs:

- Review: `eye:review-window-files`, `eye:review-window-diff`, `eye:review-comments`, `review-diff-gutter`,
  `review-uncommitted-only`, `task-tint-review`.
- Git: `git-graph`, `git-graph-detail`, `git-refs-popover`, `git-row-menu`, `git-repo-settings-dialog`,
  `git-stash-dialog`, `git-diff-split`, `git-diff-inline`, `git-file-blame`, `git-compare`, `git-repo-rows`,
  `git-repo-tabs`, `eye:git-search`, `eye:git-uncommitted`, `eye:git-window-detail`.
- Terminal: `eye:terminal-window`.
- ADE: `eye:ade-main`, `eye:ade-activity-notes`, `eye:ade-note-composer`, `eye:ade-add-popover`,
  `eye:ade-archived`, `eye:ade-sessions-tab`, `eye:ade-setup-log`, `eye:ade-agents-context`,
  `eye:ade-agents-settings`, `eye:task-files`, `ade-sessions-menu`, `ade-repos-page`, `ade-branch-tip`,
  `ade-link-target`, `ade-later-shelf`, `plan-branch-tip`, `plan-branches-review`, `plan-day-bars`,
  `plan-weekend-band`, `links-card`, `links-wide-details-10pr`.

Captured, not viewed: `ade-links`, `links-related`, `links-sections-wide`, `links-wide-details`,
`plan-branch-plain-tip`, `plan-branches-pending`, `plan-branches-stacked`,
`task-tint-plan`, `task-tint-details`, `ade-details-head`, `ade-plan-board`, `ade-plan-card-repo-chips`,
colour-band `ade-repos-page`, `ade-review-bar`, `files-window-title-band`.

Not compared: review commits tab (no mock data on either side), workflows, approvals in ADE, ADE context
menus and drag states, terminal selection, link hover, search, scrollback and IME, hover states.

### Connection editor, filters, settings, MCP settings

Both sides built at `bbe9042115`. Same paths, numbers and Open rule as above.

High:

- `settings-Mobile`: port stepper collapses and hides its value. `kira-shell/src/settings/mobile.rs`.
  Fixed.

Medium:

- Connection editor: field gaps 6, web 12. `kira-connect/src/file_form.rs`, `mcp_tab.rs`,
  `mcp_tables.rs`. Fixed.
- Host, database, user, password, pre-connect and MCP description boxes lack the data font. Fixed.
- "Change engine" bordered, web ghost. Mode toggle has no outline. Port and number boxes 120 wide,
  web 96; row threshold 200, web 160. Colour swatches 3 high. Checkbox labels and description indent
  differ. `file_form.rs`. Fixed.
- Pre-connect command box 64 high, web 128. `file_form.rs`. Fixed.
- MCP tab: "Read masked data" label and the "Allowed tables", "Review results" legends are small
  hints. `mcp_tab.rs`, `mcp_tables.rs`. Fixed.
- MCP tables: filter box full width with no placeholder, web 224 with "Filter". The privacy review
  search had no placeholder either. `mcp_tables.rs`, `listing.rs`. Fixed.
- `filters`: intro in the body, web header description; headings and All, None differ; cached note
  and footer connection name lack their styles. `filters_dialog.rs`. Fixed.
- MCP settings: switch descriptions large and muted, gaps tight. `mcp_settings/server.rs`. Fixed.
- Settings panes: field gaps 8 or 6, web 12; field sets 16. `kira-shell/src/settings/`. Fixed.
- Settings: protected branch patterns and git path lack the data font; agent select small; API HTTP
  version group has no outline; capture status bright and large. Fixed.
- `settings-Mobile`: agent input text says "Agent", web names the agent ("Claude Code"); network
  lines bright and unpadded; switch descriptions use large line height. `mobile.rs`. Fixed.
- Connection editor tabs scroll away with the body; web keeps them pinned and scrolls only the tab
  content. Fixed: `Dialog::pinned`.
- MCP access choices are separate buttons with a blue border; web draws one joined group with a
  filled choice. Fixed: `toggle_group` disabled values report disabled.
- `filters`: lists have a frame; web lists are filled and borderless (`Card variant="list"`). Fixed:
  `list_box(..).filled()`.
- Disabled or read-only inputs (cache usage and hit rate, capture shortcut) are filled; web draws no
  fill. Fixed.

Low:

- YAML editor 288 high, web 252. Fixed: the web host is 18 px per line plus 18, at least 160
  (`min-h-40`), measured on env (162), script (234) and repo settings (288). `config_yaml_height` in
  connection, env, script and repo editors. GPUI counts the stored file, web the draft at mount.
- Filters preview counts not bold. Fixed (`5237eda50e`).
- Warning alert lines 18 apart, web 16.5 (`settings-Mobile`). `kira-ui` `alert`. Fixed (`77d6abe77e`):
  both 18 apart now.
- "Read masked data" label sits about 3 low. Now 1.4 low (row-check line is `inline_state`, as web).
  Fixed: `Field` body gap is `S_2` (4), checkbox descriptions use `field_help` leading, throttle notes
  flow as one paragraph. The 11 px drift is gone. Every MCP tab line now sits within 1.6 px (checkbox
  and field labels 1.4 low, hint text 1.4 high: line-box centring), so no offset accumulates.
- Hosts empty state not centred in the free height. Prompts "No prompts" about 5 high. Fixed (`78254c242f`).
- Approvals temporary variable rows about 5 low, OTP label column wider, "Available for 60 min"
  indented. Fixed (`8bc032c486`).

No difference found: new connection dialog, privacy tab and review, approvals dialogs, exec review,
operations list and detail, Advanced settings. Start view centring is the recorded `workbench-shell`
decision.

Not compared: settings CLI tools and About (no mock in the capture), File types content (error on
both sides), MCP settings Connections, Scripts, Exec and Temporary variables panes, paste credentials
and DataGrip dialogs, approvals colour band pictures.

### Recheck of Fixed lines

Both sides pictured again at `dd88618954`, plus the fixes above for the docker and settings states. The
other Fixed lines hold. Seen in passing, all Open:

- Meter fill ends are square; web rounds them (docker engine cards). `kira-ui` `meter`.
  Fixed: the outer parts round their own ends.
- `Raw command` is not underlined; web underlines it (approval dialog).
  Fixed: `Disclosure::underlined`.
- `approvals-review-resized-row`: the result table has row rules, an expand button and a shifted header.
  Fixed: no rules, header one row high, view tabs beside the grid; a dragged row grip no longer shows the
  expand button.
- `connection-privacy-*`: empty-state text does not wrap at its max width, and a scrollbar shows.
  Wrap fixed (`empty_state` hint, 384 px). Scrollbar rejected: web keeps the same 12 px gutter and draws its
  thumb while the pointer is over the scroller (`base.css`), as GPUI does; the web capture paints none.
- Select chevrons are slightly larger than the web's.
  Fixed: `form_select` and the masking kind face.
- `studio-tabs`: the inactive tab shows a close ×; web shows it on the active tab, on hover or keyboard focus.
  Fixed, in every `tab_strip`.
- Incognito eye sits after the tab title; web puts it before (`TabStrip.vue` `indicatorFor`).
  Fixed: `TabItem::indicator`; a kind's badge now shows beside it.

### Request: editor syntax colours (owner decision)

The web's magenta `sum` and grey `*`, `=`, `NOT NULL` are Monaco `vs-dark` base rules (`predefined.sql`,
`operator.sql`) that win over `monacoTheme.ts`'s less specific `predefined` and `operator` rules
(`inherit: true`). The gold brackets are Monaco's bracket pair colourisation. None of these colours is a
`--kira-syntax-*` token. Choose one:

Owner decided: GPUI copies Monaco. Done: `kira-editor` `monaco.rs` lays `predefined.sql`, `operator.sql` and
bracket pair colours over the grammar's, in editors, diffs and read-only code; the colours are
`kira_ui::tokens::monaco`. Both apps have a dark theme alone, so there are no light values. As on the web,
SQL, JavaScript, YAML and Markdown colour brackets; JSON, XML, Mongo, Redis and plain text do not.

### kira-data: what the shared list blocks still lack

Done: `virtual_list` has `data`, `label`, `own_press`, `padded`, `gutter` and `ListHandle::kept_scroll`;
`doc_list` draws through it. `list_box` has `bare`, `Height::ListShort` is 96 px; the pending diff list
uses both.

### Request: scale steps (kira-git and review window)

Raw lengths left for want of a step: badge 3px inset and 190px label cap, ref picker 10px dot, repo settings 128px field,
toolbar 260px cap and 384px width, review window 256px error line, removed list 160px cap and 32px column, submit
field 96px floor, review commit 44px head, prompts 160px path list, and the relative shares 0.4, 0.7, 0.2, 5/12.

### Request: an inline editor inside a pressed row (kira-ui)

`row_action` stops Enter and Space, so a text box inside it takes no space. The rename box of a
collection row (`kira-api/src/row.rs`) and of a repo row (`kira-git/src/repo_rows.rs`) each stop the
click by hand. Wanted beside `row_action`: `row_editor(element) -> Div`, which stops the left press
and leaves every key to the box. Both rows then use it. Until then `lint:dup` counts the
collection row in `gpui-hand-press`.

Done: `row_editor` is in `kira-ui`, the collection row uses it. The repo row (`kira-git`) uses it too. **Fixed**.

## N4 and N5 screens

- `kira-ui` `list_row` check rows: a disabled state, a slot before the box (depth and twisty), and the
  square reporting its checked state. Filter object rows and MCP table rows keep their own box and name
  click until then. Fixed (`a0f93bb16d`, `bbe9042115`).
- `kira-ui` `list_box`: a way to track a scroll handle. The filter object list keeps its own box. Fixed (`a0f93bb16d`, `bbe9042115`).
- `kira-ui` `Height`: a 256 px list step, the web's `max-h-64`. Privacy review list is 224 px. Fixed (`a0f93bb16d`, `bbe9042115`).

## kira-data and kira-ops: style steps left

Done: `Field`, `SecretInput` and `FormTextarea` have `fit`, the `ops` input helpers return the input or
take a `fit`, and `muted_xs_of`, `clipped_medium` and `glyph_line_sm` take the three hand-styled lines.
Kept: the Docker key and value row's key box, which also must not shrink (`Fit` has no such case).

Done: `list_row` check rows have `disabled`, `before_check` and a square reporting its state,
`list_box` has `track_scroll`, `Height::ListTall` is 256 px; the filter lists, MCP table rows and
privacy review list use them.

## N3 eye check: API, gRPC, variables

Web against GPUI, read by eye.

Fixed in `kira-api` (High):

- response, history and Raw empty states sat at the pane's top; web centres them in the pane.
- import curl: command box in UI font and half the web's height, warning as plain text.
- dynamic values: bordered short list, names and samples unmarked; web has data-font names and blue chips.
- variable history opened at the pointer; web opens under the row's name cell, data-font values.

Fixed in `kira-api` (Medium):

- settings: inherited HTTP version toggle not dimmed; cookie jar line and global link missing.
- form data Text/File toggle without the web's bordered group.
- body: code language select filled the bar, `Content-Type` caption beside the modes, Beautify a text button.
- environment menu: no separator under "Active".
- environment dialog: colour behind a menu button (now `swatch_row`), form without the web's inset.
- matrix rename items drew the text cursor, not the pencil.
- copy as curl: command box as import curl, dialog at the web's `xl`.

Fixed in `kira-ui`, `kira-core` and `kira-editor`: menu icon size, separators and position; Save key
hint; disabled number field (web draws no spin control at rest, so none added); read-only textarea
fill; dialog subtitle; tab close cross; named UI font for the form data toggle; edit raw URL
underline.

Not `kira-api`:

- `kira-ui` `module_start`: centred, web pins it to the top (API start). See `workbench-shell`. Fixed
  (`d536fd77c8`).

## P965 Part 2 audit, `kira-api` (seams still missing)

All added and adopted: the lengths are named in `scale.rs`, `value_button`, `focus_cell`, `drag_count`, `drop_into`,
`DRAGGED_ALPHA`, the head-less `table` and the chord on `SaveFooter`.

## P965 Part 2: kira-shell, kira-app

- `kira-ui` `error_text`: no test id setter; `kira-shell` wraps it in `field_error`. Open: a test id only, nothing visible.
- `gpui-form-submit` does not read `chorded`: the git credential prompt answers Mod+Enter there. Fixed: the
  family reads `chorded(div()`.
- `kira-ui`: no table row block for `pressable`, row menu and row tint. Fixed: the operations row is a `list_row`
  with `overlay` for its hover buttons.

## API and shell dialog look check

All four closed: the group's control draws no border of its own (`secret_input`); the agent
auto-approve box uses `form_checkbox().field_label()`; the import curl example is
`form_textarea().example()`, which wraps; the body language select is `FormSelect::hug`.

## Shared-block eye check: git, review, data, Docker

Web `visual` beside GPUI `look`, 45 specs, 42 states paired. Dumps missing only for states not in the run.

Fixed:

- stash dialog: `( -u )` and `( --keep-index )` drew spaces inside the brackets.
- documents view: toolbar and filter bar 32px; web `h-bar` 34px, no rule.
- review pane head: ref names in the UI font, names cut to three letters while the summary stayed whole.
- review pane rows: delta status and reviewed count clipped instead of wrapping; no commit icon; `px-2`
  rows drawn with 4px padding (`disclosure` gained `section`).
- repo settings: choice groups without the web's border.
- data grid: `Clear` disabled while a typed, unapplied filter showed; web keeps it enabled.
- picker trigger label at 14px; web 12px.

Fixed after, checked by `look` pictures:

- text line height: windows open with `window_root`, the web's 1.5 in place of gpui's 1.618. Over the
  132 states, values differing from web went from 13274 to 12810.
- review window panes: rounded cards on the chrome, as `paneFrame`.
- find bar: search icon, clear button, `w-52` field, host items before the count, close at the end.
- file viewer text starts at the top, as the web's editor.
- review thread text 12px.

Fixed once their files were free:

- commit detail pane drew a divider the web lacks: `repo-graph-split` is `split_panes(..).unruled()`.
- refs popover kept a fixed height: the `branch-trigger` picker is `.fitted()`, its body sized by content.
  Its cap is the web's: `PickerPopover::max_height(Height::ListXl)`, 520px or the room under the
  trigger, whichever is less.

Review window toolbar 4px shorter than web: **Fixed**, the send bar's gap and padding (`send_bar.rs`).

Not compared (no visual spec): git search, uncommitted and conflict states outside the review pane, worktree,
force push and rebase dialogs, Docker volumes and networks, S3 upload.

## List table eye check

Web against GPUI, read by eye: stream (Kafka, SQS, cell open), Redis key-value with a row picked,
console key-value, documents, Docker engine overview. Console key-value, SQS stream and engine
overview have no `visual` spec; a temporary one, not committed, dumped them.

Fixed:

- stream and key-value cells lost the box of one line with its own bottom rule, and the row number
  filled the whole row. The list table rules a `line` cell box; key-value rows have no row line
  (`open_rows`).
- stream cells cut one character early: text now clips at the cell's edge (`unbroken`).
- console key-value drew dividers and row rules the web lacks, a bright field name and a fill across
  the row. The web fills the picked field alone.
- console result strip lacked 4 px above and below, so every result sat 8 px high.
- Docker overview container table: fixed column widths. Name, Image and Ports now share as the web's
  `1.2fr 1.4fr 0.8fr`; the card is flush; running names are medium; dashes are body size.
- Docker `Measure` button lacked its icon.

Kept:

- Docker overview image and ports cells clip without an ellipsis, as other shared-width cells do:
  one is shaped at every width a share is tried at.
- key-value: GPUI fills the picked row. The web sets `aria-selected` and draws no fill.

Documents: no difference in the head line.

Open, outside the table:

- Docker engine overview: stat and disk cards a few px shorter than web, so the container table starts
  about 15 px higher.
- Docker panel section counts draw a round chip; web draws a plain count.

## Settings panes compare

All 20 sections pictured on both sides. Fixed: missing Data pane, switch and field label look, Studio MCP
panes, agent select width and indent, reset button ink, select text position, font preview size. CLI tools,
File types and About still have no mocks for their reads, so only their error state was compared.

Left:

- Fixed: scrolling panes were 12 px wider than web, which keeps a scrollbar gutter once a pane overflows.
  A plain scroll column now asks for it with `Thumbs::gutter`.
- Fixed: row density preview lacked the web's 1 px right edge. Its table now asks `Table::end_edge`;
  `Table::dividers` still leaves the last cell open, as the web's `Table columns` does.
- About error: web prints a plain field description, GPUI the shared red query error with Retry. Kept
  the shared part.
- Connection rows, script rows, temporary variable rows and exec rule rows: pictured from the fixtures of
  `tests/visual/settings-rows.spec.ts` (`picture: false`, look compare only). Fixed:
  - list rows were 6 px lower than web: they stand on the web's `double` row (`dialog_row`);
  - temporary variables: no list card, rows 8 px low, cross for the web's trash, `screen-full` for
    `unfold`, intro 8 px high. The row is shared with the approval cards;
  - exec rules: verbs and effects wrapped under the targets; targets in the UI font; buttons 6 px larger.
  Fixed: a long URL target broke at `/` first; it now breaks at any character (`mark::break_anywhere`),
  as the web's `break-all`.
- Scrollbar gutter (`Thumbs::gutter`) and the preview's right edge (`Table::end_edge`): pictured, both
  as web.
- Fixed: a cut connection name in the project tree had no ellipsis; the name now shrinks, as the web's.
- Approval cards, which share the temporary variable row, pictured (dialog, toast, API input, kubectl,
  kept secret, result reviews). Fixed: trash for the web's cross (the settings list keeps its trash),
  heading to row gap 2 px short, expiry text 1 px large.
- Fixed on the approval cards: Raw command toggle 2 px short (it now has the web button's 1 px border),
  gap under the request address 2 px short, gaps between typed-value rows (so around "Replace earlier
  values") 2 px short.
- Fixed on the kubectl command card: headline 2 px shorter than the web's, values 9 px further left.
- The other four kinds (`db.exemption`, `script.run`, `task.create`, `worktree.prepare`) pictured, closed
  and with details (`tests/visual/approval-kinds.spec.ts`, `picture: false`). Fixed:
  - details rows stood 2 to 6 px apart, web 6; script params and env had unaligned values and large names;
  - task brief sat in a padded ground of its own; web is flush;
  - on every card: verdict icon 2 px small, fact icon 1 px large, verdict line gap 4 px (web 8),
    countdown a size large and too bright, Details chevron 1 px large.
- Left on the approval cards:
  - name and value lists past three rows fold behind "+N more" on the web; GPUI lists all. Not pictured;
    seen in `ApprovalPairs.vue`.
  - SQL formatter: web keeps a trailing comment on its line (`notes /* big */`), GPUI breaks before it.
- Other compare rows are mark placement: web marks the inner input of a number field, GPUI the framed box.

## Data-font key/value lists and the run file command box

Web and GPUI pictured and measured side by side at 1400x900, with temporary look states.

- Container Details, gRPC response metadata, operations detail: keys and values sit as the web's. No
  difference in the list.
- Stats input/output list: matched. Around it, fixed: CPU and Memory now share a row from the web's
  768 px, cards are 12 px apart, figures are medium, header CPU and RAM use the data font at the web's
  `w-28` and `w-32`.
- Image, volume and network details: list matched. Around it, fixed: Details and Used by share a row,
  Used by rows start at the left, Raw is 320 px in the data font with the copy button over it.
- `paste_panel` and the sandbox popover have no data-font values.
- Run file command box: 160 px, web 156. GPUI draws whole-pixel lines (20, web 19.5). The editor now
  gives the added height back (`SuggestField::rows`), and its last line runs into the padding.

Left:

- The narrow no-break space of a time (`10:13 PM`) is narrower in GPUI's data font, 3 px on a date.
- Web bug, not copied: image Created shows 1970, as `ResourceDetail.vue` passes seconds to
  `formatDateTime`.
