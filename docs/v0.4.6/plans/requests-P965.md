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

- `kira-ui`: add the engine brand icons the web's `EngineIcon` draws; the tree and the view heads show a generic glyph.
- `kira-ui` toggle group: inner buttons keep their corner radius inside a joined outline group (`page-size-*`, `keyvalue-page-size-*`).
- `kira-ui`: toolbar icons draw at 12px; the web's at 13px.
- `kira-ui` `action_button`: a disabled button reports opacity 1 in the dump, the web 0.5 (`pager-*`, `toolbar-stop`).
- `kira-ui` `form_input`: no text alignment; the web centres the pager's page number.
- L1 open, own crates: query box ligature draws `<=` as one glyph and leaves the value uncoloured (`data-grid-filtered`); document tree rows 1.5px shorter and 2px left; connection privacy tab radius and texts
  (`connection-privacy-*`); key-value row margin. About 5900 compared values of 25
  L1 states still differ, many from shell and `kira-ui` causes above; see `report.md` after
  `bun apps/kira-space-gpui/specs/look/compare.ts`.
- L1 pictures also read: document view (GPUI card head has no resting fill, no engine brand icon in the view head),
  S3 browse (no "0 loaded" label, no "No data" empty state), schema dialog (description larger, note text accent
  coloured, no mono spans), privacy tab (no section cards or uppercase section titles). Open.
- L1 numbers: the 19 `specs/visual/studio` L1 states went 5564 to 4617 differing values; most of the rest is shell
  chrome, `kira-ui` causes above, and editor text (`kira-editor`).
- L1 not L1's: 4 `colour-band` look failures (approvals dialog header, proof `ade-task-band`, git `repo-row`,
  automations `script-s-a`); `ade-agent-settings` and `ade-agents-tab` UI specs fail with no mock for
  `kira:agentport:list`.
- L1 all L1 pairs read (data grid and cell editor, console, completion, find, error, connection dialog, privacy
  empty and review, definition structure, studio tabs and tree, console run tooltip, repo row menu). Still differs, open:
  - `kira-ui`: tooltip opens below the trigger, the web's above (console run); query-chrome selects and the
    definition Structure/Source toggle lack the border (`cell editor` format, `segmented`); module start view as L5's.
  - `kira-data`: console result pane
    opens about 100 px higher and its result tab has no chip; find input has no search icon and clear button.
  - `kira-editor` (other writer): completion list rows are taller and have no kind icon.
  - `kira-data`: a failed read gives the web's filter box a red border (`studio-tabs-hover`); GPUI draws none.
  - `kira-git` (other writer): the empty repo panel lacks the centred icon, its hint sits at the top (title-bar tooltip).
  - `kira-data`: stream timestamp and attribute cells show their full text; the web truncates them.
  - `kira-connect`: privacy kind picker draws the caret before the label (needs a `kira-ui` select).
  - Studio tabs multi-selected: the web run reads Meta as primary modifier (mac user agent), so its Control-click
    activates; GPUI on Linux selects. Not accepted: the state needs a modifier both hosts read alike.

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
- Engine brand mark: the tree, engine picker and DataGrip import draw it. View headers (data,
  document, console, stream, browse, definition, key-value) do not yet; the approvals list is the
  shell's.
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
- Compare view: an open section's editor is about half the web's height.

### Not mine, seen in L2 specs

- `approvals: header band and target chip` passes after the merge; `proof: window title band` too.
  Only the gutter spec above still fails.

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
