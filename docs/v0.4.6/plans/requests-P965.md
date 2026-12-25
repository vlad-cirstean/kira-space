# P965 requests

One line each: need, wanted owner, blocked slice, status. Only the owner edits a frozen crate.

## L4 API and variables

- `kira-ui` `SuggestField`, `form_input`, `search_field`: data font and placeholder size and inset as the web's; placeholder of the matrix new-name and filter inputs draws 1.5 px smaller and 10 px right. Looks `*variables*`, `http-request-view`. Open.
- `kira-ui` `segmented`: the web's bordered group (`grpc-tls-toggle`, response Pretty/Raw). Looks `grpc-request-view`, `http-request-view`. Open.
- `kira-ui` `FieldTable`: cells mark the bordered box where the web marks the inner textarea under `field-box`. Look `http-request-view`. Open (row height, data font fixed).
- `kira-ui` radio control: the matrix environment activate is a 14 px radio on the web, a 22 px icon button here (`matrix-activate-*`). Open.
- L4 numbers: 16 states, 14612 values, 1270 differ, 51 accepted. Open largest: response diff editor, history rows,
  matrix env picker and column chips, request view root 3 px taller than web (shell).
- L4 pictures: all 16 states read. Further open differences, by owner:
  `kira-api` gRPC metadata pane (headings not uppercase, values not in data font, name column too wide),
  variables view target picker (caret before label, no border); `overlay/dialog.rs` compare-responses dialog sits lower than the web's.

## L1 data

Look, 27 L1 states: 3147 to 2304 differing values, 196 accepted, 0 dead. Open:

- `kira-ui` filter and search boxes (`filter-*-input`, `document-search`, `document-sort`, `stream-filter-*`,
  `console-search-input`, `field-box`): the web names the inner input of a `field-box`, GPUI the bordered box.
- `kira-data` definition tables: fixed column widths; the web's table sizes columns by content.
- `kira-data` console result pane opens about 100 px higher, its result tab has no chip, find input has no
  search icon and clear button; a failed read gives the web's filter box a red border (`studio-tabs-hover`).
- `kira-connect` privacy tab: rule and review labels are muted with a 6 px gap on the web; `FormCheckbox`
  has one label look.
- `kira-editor`: editor lines, suggest widget rows and kind icons, query ligature `<=`.
- `kira-ui`: tooltip opens below the trigger, the web's above (console run); `segmented` toggle has no border;
  disabled toolbar buttons report opacity 1.
- Studio tabs multi-selected: the web run reads Meta as primary modifier (mac user agent), so its
  Control-click activates; GPUI on Linux selects. Not accepted: the state needs a modifier both hosts read
  alike.
- Shell chrome and tree rows in page dumps: shell.

## L5 operations and special windows

Read by eye: all 18 L5 states. Look now: 867 paired nodes, 22657 values, 869 differ, 2026 accepted,
0 missing. Fixed: uppercase titles, data fonts, log box and line toggles, endpoint picker, section
counts, operations dock and detail, proof tabs, frame, header and grid, files mode toggle.

Open:

- Restore dialog (`restore-*`): row heights, y places, "Not restored" row width. Shell closure.
- Shell chrome in page dumps (window, title bar, status bar, panes, module start view). Shell closure.
- `kira-data` proof window: no "Save screenshots" button. Blocked, owner decision: the web draws the
  DOM to a canvas. GPUI 0.3.0 captures a window only through `Window::render_to_image()`, gated on
  `test`/`test-support`, which `lint:crates` forbids outside test crates. The screen-capture feature
  records screens, not the window. Options: allow gpui `test-support` in the shipped app with a
  narrow guard exception, or vendor gpui and expose the call. Then: crop to the proof centre,
  encode PNG/JPEG, split button and menu, status strip, ready wait, location. The `ProofService`
  shot methods exist in `kira-wire`. Specs `proof-copy-all`, `proof-window`, `proof-stale`,
  `proof-task-band` stay pending for this part.
- Compose group rows: `uniform_list` has one row height, so they are 44 px where the web's are 28 px.
- Engine brand mark: the approvals list does not draw it (shell's).
- Title band, start view, status bar and pane radius differences in these page dumps: shell.

## L2 git

Read by eye: git graph, graph with detail, refs popover, repo settings dialog, row menu, stash
dialog, repo rows, repo tabs, repo row menu, uncommitted review, split diff, inline diff, file with
blame, compare. Look at last run: 14 states, 374 paired nodes, 8574 values, 958 differ, 60 accepted.

### kira-ui (L6 / writer 1)

- `picker/popover.rs`: trigger lacks border, branch icon, caret, 12px text; popover keeps a fixed
  height instead of fitting its rows.
- `forms/choice.rs`: `toggle_button` always prints its label. Web review list-mode and diff-mode
  toggles are icon only with a hidden label; need an icon-only option.
- `forms/choice.rs`: recording builds draw the `-option-N` marks over the select, so the value looks
  doubled. Hide them.
- `forms/input.rs`, `number_stepper`: textarea padding cuts the second line; the stepper shows no
  value and draws `- +` where web has spin arrows.

- Section headings (settings legends, picker sections): web is uppercase by CSS. Need a text
  transform that keeps the mark's text.
- `tree/row.rs`: a leaf always keeps the twisty column. Worktree rows need none (text 18px right).
- Module start (all modules): web title is `text-kira-xl`, icon 24px; `empty_state` draws smaller.

### kira-shell (L6)

- Git graph tab: web is pinned and icon only; GPUI prints the title, and on file tabs keeps wider
  chrome. Tab underline, status bar height and head bottom borders differ.

### kira-editor (L1)

- Diff: no hatched filler for lines missing on one side; added and removed colours and markers
  differ.
- File view: inline blame after the cursor line draws nothing, though the `editor-blame` mark is
  there.

### kira-review, kira-git follow-ups (parity, not look)

- Review diff has no comment gutter or thread layer: `review diff gutter and open thread` cannot
  finish on GPUI (its `ade-v2-review` gutter specs are already pending).
- Detail pane starts closed and has no narrow-width collapse; web starts open when wide
  (`repo tabs` state). Its empty state is a plain line, web centres icon and text. Opening it by
  default needs Escape to close it with nothing focused (web listens on the window): the graph
  specs' close helper fails otherwise, also with the graph focused on first draw.
- A restored review diff tab shows no Alert with Retry when `review.resolveBase` fails
  (`ui-leftovers` pending case).
- `color-rails` swatch case asserts `toHaveClass`, which a mark cannot answer; its other case
  needs ADE mocks on GPUI.

### Not mine, seen in L2 specs

- `approvals: header band and target chip` passes after the merge; `proof: window title band` too.
  Only the gutter spec above still fails.

## M6 git and review

Raw sizes the git and review screens still hold. Each needs a named value or a component in
`kira-ui`; none matches a scale step by meaning.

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
  `connection-privacy-tab`). `secondary()` is 11 px regular, so it was not used. Open.
- `kira-ui` `scale.rs`: no value for `w-30` (120: connection form port and timeout fields, MCP tab, paste panel), `w-48`
  (192: variables filter), `max-h-32` (128: gRPC schema), `max-h-40` (160: compare headers), `max-h-50` (200: project
  error), `max-h-56` (224: filter lists), `max-h-105` (420: import dialog), `h-60` (240: raw exchange), `w-105` (420:
  start view), `min-w-16`/`min-w-5`, `min-h-9` and `w-36` of the variable popover, `pl-8` (environment dialog). Open.
- `kira-ui` `table`: no head-less form, so the folded rows of the compare dialog stay hand-built. Open.

## M4 operations and Markdown

`kira-ops` share 42.7 to 76.9 % (90.1 % without layout-only), own look 72 to 39. Raw values 0 in both crates.
Web compare, 17 operations, proof and Docker states: 1020 to 1022 differ, both the accepted new
`docker-detail-header` mark.

- `kira-ui` edited by M4, additive: named lengths in `scale.rs`, `Width::W48`.
- Smart badge now draws as the web's `SmartBadge` (13 px, info colour). Script dialog fields use
  `kira-ui` `field` (muted medium label). No look state draws either: not checked visually. Open.
- Docker log toolbar: left within 4 px of the web, the sum of whole-pixel text widths. Operations
  filter: no differing box left in its states. Markdown table: text within 2 px.
- `automations-script-body.spec.ts` "the command field suggests": fixed. A multi-line grouped field drew its textarea
  one line high inside a taller box, so a click below the text missed it and typed keys went to the dialog. The wrapper
  in `kira-ui` `forms/input.rs` now stretches the editor.
- `copy-coverage-git.spec.ts` branch picker (`stash@{0}`) and `copy-coverage.spec.ts` documents toolbar (`FILTER`,
  `SORT`): pass on GPUI. The stash ref is data text; the prefixes come from the catalog.

## M2 shell and app

- `kira-ui` additive edits made by M2: `scale.rs` named shell and window lengths and `Space::S0`; `KiraStyle::semibold`; `toned`, `data_text` with gallery entries. Done.
- `kira-ui` `tab_strip`: pinned icon-only tab, underline and file tab chrome as the web's. Open.
- `kira-shell`: share 63.8 % (84.4 % without layout-only), target 75 % not reached. Hand-built bars, heads, bordered boxes, tables and chips in approvals, settings, operations and config review still stand. Open.
- `kira-shell`, `kira-core` restore dialog row heights and "Not restored" row width; title bar; module start view; status bar metric cell widths and text size. Open.

## M5 data screens

- `kira-ui` `table`: the row height is fixed; the web's `h-row` follows the density setting. Blocks
  `table` in `kira-data` definition tables (content widths) and the referenced-row preview. Open.
- `kira-ui` `find_bar`: the web's input has a search icon and a clear button, is narrower, and the
  host's note sits before the counter (`console--console-find`). Open.
- `kira-ui` `SuggestField`: an error border for the filter box of a failed read
  (`studio-tabs-hover`). Open.
- `kira-editor` look, not done by M5: suggest widget rows and kind icons, query ligature `<=`, diff
  hatched filler and added or removed colours and markers, inline blame. Open.
- `kira-data` S3 object pane has no download button; the web's has one. Feature gap, not look. Open.
- `kira-data`: share 67.8 % (89.8 % without layout-only), target 75 % not reached; `own/kira-data` 102
  (was 167). Still hand-built: definition tables (need the `table` density), grid-like key, stream and
  document rows, view roots, the console result chip (no `kira-ui` chip with a close button). Open.

## P965p2 M review

The share counter now sees `h_flex`, `v_flex`, `medium`, `semibold` and calls a method of the same name
used to hide. `lint:gpui-style` is red on `own/kira-shell` until M2 draws these with components;
the baseline stays.

- `kira-shell` (M2): `own/kira-shell` 169, baseline 156. Newly seen sites, under `src/`:
  `agent_usage.rs:382`, `approvals/card.rs:129`, `approvals/exec_card.rs:289`,
  `approvals/exec_value.rs:86`, `capture_window.rs:322`,
  `config_sync/review.rs:259`, `:328`, `:339`, `:409`, `:419`, `:435`,
  `operations/detail.rs:442`, `:504`, `:701`, `prepared_bar.rs:137`, `settings/agent.rs:369`,
  `settings/appearance.rs:342`, `settings/cli_tools.rs:76`, `settings/llm.rs:475`,
  `window.rs:315`, `:335`. Open.
- `gpui-card` now also sees `row`, `column` and `radius` boxes. Within baseline, still hand-built:
  `kira-connect/src/engines.rs` engine tile (selectable card), `kira-ui` `tab_strip` tab. Open.
- `kira-shell`: `spacer()` with children is a content box; use `grow()` (layout in the share count). Sites in
  `approvals/{exec_card,kinds,panels}.rs`, `config_sync/review.rs`, `host_indicator.rs`,
  `operations/detail.rs`, `running_ops.rs`, `settings/{agent,cli_tools,config_sync,hosts,llm,mcp_kept,mod}.rs`,
  `status.rs`. Open.
- `kira-ops` `docker/panel.rs` resource rows (M4 writer): `list_row` has no screen caller. It needs a
  caller-supplied focus handle and a note beside the title, then the image, volume and network rows move
  onto it. The rows now use `row_box`, which takes a focus handle; `list_row` still has no caller. Open.
- `Width` steps still spelled as one-screen constants: `SLOT_W`, `FIGURE_MIN_W`, `STATUS_CELL_W`,
  `REVIEW_LIST_W`, `DOT_W`, `CONTAINER_MEM_W`, `CONTAINER_ACTIONS_W`, `RESOURCE_TAIL_W`, `USAGE_BAR_W`.
  Their callers are under edit. Open.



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
else a guess. Paths are under `apps/kira-space-gpui/crates/`. All Open.

High:

- `docker-restore-dialog` (engine overview behind it): CPU and Memory cards lack the chart box. Web
  `StatsSparkline` paints `bg-field rounded`; `sparkline` paints nothing under 2 samples.
  `kira-ops/src/docker/common.rs`.
- `docker-restore-dialog`: DISK card has no refresh button before the first measure; web always shows
  it. `measured_section` adds it only `if has_data`. `kira-ops/src/docker/common.rs`.
- `docker-restore-dialog`: container table rows 44 px, web 30. `kira-ops/src/docker/overview.rs`.
- `docker-restore-dialog`: every container row shows logs and stop or start buttons; web shows them
  on hover or focus only (`rowActions`). `kira-ops/src/docker/overview.rs` `container_line`.
- `connection-privacy-*`: footer Duplicate, Delete, Test connection sit right, beside Discard; web puts
  them left. The `flex_1` spacer is wrapped in a `div` that does not grow. `kira-connect/src/file_form.rs`.
- `schema-dialog`: intro is large body text under the header; web has small subtitle text in the
  header. `pg_dump --schema-only`, `SHOW CREATE TABLE`, `.schema` and the connection name lose the data
  font. Footer note is bright, web muted. `kira-data/src/console/schema_dialog.rs` (changed after the
  pictures, recheck size).
- `schema-dialog`, Docker and automations restore banners: info alert body text is blue; web grey.
  `kira-ui/src/controls/surface.rs` `alert`. `http-response-headers` banner is blue on both.

Medium:

- `api-environment-select`, `request-variables`: unresolved `{{missing_key}}` has no wavy underline.
  `kira-ui/src/forms/suggest.rs`.
- Same states: the `Params` count is plain text; web draws a round count chip. `kira-ui` tabs.
- `http-response-headers`: "Viewing the response" banner is inset and rounded, `Close` sits outside
  it; web banner spans the pane with `Close` inside. `kira-api` response pane.
- `grpc-request-view`, `grpc-response-metadata`, `http-request-view-at-rest`: tab shows an unsaved dot;
  web shows none. Cause not checked (`kira-api` dirty state or tab strip).
- `docker-restore-dialog`: the four stat cards have unequal heights (about 95, 108, 122); web all 116.
  `kira-ops/src/docker/overview.rs` `cards`.
- `docker-restore-dialog`: engine version chip and endpoint picker sit after the title; web puts them
  right, beside the actions. `kira-ops/src/docker/overview.rs` `header`.
- `approvals-toast`: one 36 px line with a faint box; web is a 60 px raised card with the expiry on a
  second line. `kira-shell` approvals toast.
- `agent-usage-tip`: usage popover opens about 125 px right of the web's. `kira-shell/src/agent_usage.rs`.
- `approvals-dialog`, `approvals-exec-review-curl`: code and result blocks have 16 px more left pad and
  indent guides; web has neither. `kira-shell/src/approvals/`.
- `approvals-exec-*`, `approvals-api-input`: variable name chip is grey, web blue tint; `Request`
  heading is mixed case, web uppercase (`approvals-review-resized-row`). `kira-shell/src/approvals/`.
- `approvals-exec-kubectl-select`: label column indented 28 px. Same folder.
- `http-response-diff`: `After` column starts 32 px left of the web's. `kira-api/src/http/compare.rs`.

Low:

- `docker-restore-dialog`, `runs-restore-dialog`: "Not restored" items not indented under the heading
  (12 px). Known, `kira-core/src/restore/dialog.rs`.
- `approvals-api-input`, `approvals-exec-curl-kept`: header and variable rows tighter (21 px, web 24),
  6 px name to value gap, web 12. `Review result` label heavier.
- `http-response-headers`, `http-response-history`: filter box inset 4 px; web runs edge to edge.
- JSON `true` and `false` are blue, web orange (response body, diff, approval result). `kira-editor`.
- `new-connection-dialog`: name input 8 px lower under its label. `kira-connect/src/new_dialog.rs`.
- `request-variables`: popover 10 px left; focused value input has no focus border.
- `settings-advanced`: description line height 18 px, web 15; stepper text inset 16 px, web 8;
  `Send test notification` not indented under its label. `kira-shell/src/settings/`.

Seen in passing on ADE (not in this check's list, not read in full): `agent-usage*` plan list lacks
the red and yellow CI dots on PR icons and the branch tree lines; task detail lacks the `Archive`
label, title wraps to a second line, section headings are not uppercase, ticket card spans the pane.
The dots and the label are High. `kira-ade`, `kira-ade-task`.

No differing item seen: `operations-list`, `operations-detail`, `operations-connection-chips`,
`docker-container`, `docker-images`, `docker-logs`, `runs-panel`, `run-dialog` (row focus outline
only), `automations-script-rows`, `grpc` metadata pane, `variables-matrix`, `variables-matrix-narrow`.

Not covered:

- No look state draws the Docker disk table with data, container CPU and memory usage bars, a field
  error on the listed screens, or the script dialog fields.
- `connection-privacy-review`: the web picture is not scrolled to the review list, so the list has no
  web reference.
