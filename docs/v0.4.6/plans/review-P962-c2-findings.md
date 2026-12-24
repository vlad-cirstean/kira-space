# P962 review: packet C2 (mask review, MCP exposure, limits, privacy)

Branch `stream/p962-c`, tip `d6784504`, base `e678ff33`. Commits `02ad05f8`, `8acb495d`, `fd5348af`, `0aeeb286`. All findings state: open.
Files without a crate are `apps/kira-space-gpui/crates/kira-connect/src/`. Other crates are under `apps/kira-space-gpui/crates/`. Web paths are
under `apps/kira-space/frontend/src/studio/` unless they start with `packages/`. Lines are at the tip.

Counts: critical 0, important 5 (one is a web defect, one is missing tests), minor 8.

Method: every C2 file read in full against its web twin and the Go edit path. Reuse: `primitives.md`, `families.ts`, `codegraph_explore`.
Nothing compiled, no test or lint run: every failure below comes from reading.

The C1 fixes (`4b9d4d99`) landed after the tip. Their `file_dialog.rs` part was skimmed only; it touches no finding below.

## Important

- **C2-1: timeout `0` typed into a file without the key is dropped.** `file_dialog.rs:899-909` (`set_leaf`), called from `:875-883`.
  - `(None, Some(n)) => n.as_f64() == Some(0.0)` treats 0 as "same as missing". `mcp.statement_timeout_sec` missing means 10, not 0.
  - Failure: open a file without the key, select all in the timeout field, type `0`. Field shows 0, model and draft text do not change, the
    enforcement text still says 10 s, Save stays disabled. With another edit it saves without the timeout. Web saves 0.
  - Stepping 10 down to 0, or emptying the field first, works: then a value is held.
  - Fix: compare a missing leaf with that leaf's own default.
- **C2-2: rule kind can be changed while the YAML does not decode, and overwrites rules.** `privacy_tab.rs:122-158` (`kind_button` has no
  disabled state), `:264-270` (`edit_rule` lacks the guard that `add_rule` and `set_reviewed` have).
  - The form then shows the last good model, not the text. `masks` is written as one whole list.
  - Failure: in YAML, add a mask rule `ssn` and set an invalid port. In Privacy, change the kind of an older rule. The old list replaces the
    text's list. Rule `ssn` is gone; after the port is fixed and saved, agents read `ssn` unmasked.
  - Web disables the whole form: `packages/workbench/src/config/ConfigFileDialog.vue:167-169`.
  - Fix: guard in `set_leaf`, so no control can write from a stale model, and a disabled state on `kind_button`. The Allow and Undo buttons
    (`mask_review.rs:475-497`) are guarded but do not look disabled; give them the state too.
- **C2-3: every render rebuilds the whole column and table listing.** `mask_review.rs:102-110,191-235,442-471`, `mcp_tables.rs:189-206,284-288`.
  - Each scroll step or keystroke clones every `ListedColumn`, rebuilds the maps, lowercases every name and clones again into rows. Server
    caps are 50,000 columns and 5,000 tables (`apps/kira-space/internal/maskreview/service.go:24-25`). Same class as C1-4. Web memoises.
  - Failure: scrolling the review of a large schema does work for all columns per frame, not for the visible rows.
  - Fix: keep derived rows until listing, rules, reviewed list, filter or search changes.
- **C2-4: web app only: limiting tables or changing column review sends no edit.** `project/connection/form.ts`, `CONNECTION_FIELDS`.
  - The list lacks `mcp.tables` and `mask_review`; unlisted keys are never sent. Also true on the current chapter tree.
  - Failure: in the web app, untick tables in MCP, or turn column review on, off, or allow a column. `diffLeaves` is empty, Save stays
    disabled; with another edit, Save writes the file without the limit. The dialog shows a limit that does not apply.
  - The port is correct: `config_form.rs` has all three leaves. Found by comparing. Needs the orchestrator: fix outside `stream/p962-c`.
- **C2-5: no test proves that a table list, column review or mask rule reaches the server.** `connection-mcp-tables`, `connection-mask-review`,
  `connection-privacy` specs; `config_form/tests.rs`.
  - Specs answer `Form` with a fixed reply and assert only what is drawn. `config_form/tests.rs` got no case for tables `[]` against missing,
    or for `mask_review` on and off. C2-4 passes all its specs for this reason.
  - Fix: assert the edits sent in the three specs (they will fail on web until C2-4 is fixed), and add the unit rows.

## Minor

- **C2-6: eight C2 cases stay pending with no reason or request.** `scripts/checks/baselines/gpui-pending.json`. 12 C2 cases remain. One has a
  request (masking prompt). Three need the approval card (C3: two "exemption dialog" cases, "a browse item names the masked read").
  The other eight name C2 views: `mcp-access` ×3 (write console, masking text, lines hidden while MCP is off), `mcp-masked` "sits above the
  mode rows", `mcp-tables` "nothing to limit", `mcp-timeout` ×2 (range error, throttle note), `privacy` "collapsed until opened". The slice is
  not done by `P962.md` until each passes or has a line. Cause not known from reading.
- **C2-7: long description shown whole, saved cut.** `file_dialog.rs:925-928`. Paste 1,500 characters: all are shown, 1,000 are saved, no message.
  Web stops input with `maxlength`.
- **C2-8: mask kinds listed twice.** `privacy_tab.rs:34-52,87-89` repeats `kira-data/src/grid/privacy.rs:86-100` (kinds, labels) and `:215`
  (number and date do not correlate). Web has one list, `maskKinds.ts`. If one copy changes, the same mark masks differently from grid and
  dialog. Move beside `kira_studio::mask::MaskKind`.
- **C2-9: engine kind sets repeated, new seams without rows.** `kira-studio/src/mask/review.rs:9-14` equals a set in
  `kira-studio/src/connections/mcp.rs:20-50`; `file_form.rs:767-783` holds local copies instead of `mcp::explains` and `mcp::estimates_rows`.
  `kira-shell/src/approvals/kinds.rs:607` and `mcp_tab.rs:430-434` map enforcement to the same three messages. `primitives.md` has no row for
  `kira_studio::connections::mcp` or `mask::review`.
- **C2-10: click on a table name does nothing.** `mcp_tables.rs:298-319`. Only the box toggles; the web row is one label. Same as C1-10.
- **C2-11: timeout stepper has no bounds.** `mcp_tab.rs:555`. The buttons go below 0 and above 3,600 into the range error; web stops there.
  `NumberStepper` needs min and max.
- **C2-12: missing hints.** `privacy_tab.rs:532-547`: the add-column field has only an accessible name, no visible placeholder. `:422-432`: the
  "table ignored" badge lacks the web tooltip that names the table.
- **C2-13: doc comment written twice.** `file_dialog.rs:893-894`.

## Checked and correct

- **No unmasked value shown or stored.** Examples use fixed catalog text. An unknown kind redacts. Match by name ignoring case, first rule
  wins, as in Go and web.
- **No write to a wrong connection.** The id comes from the dialog's own file. A listing refresh writes under the key captured at the start.
- Key regeneration asks first, uses the saved id, and open grids drop the old key on the event.
- Column review: turning on records live columns only from a loaded listing; turning off asks first. A successful refresh clears the earlier
  read error (`swr-core` `Content::commit`), so "offline" does not stick.
- Mode defaults, masked "same as read", access summary, enforcement lines and row check equal `packages/shared/domain/dbmcp.ts`. Controls are
  disabled while MCP is off.
- Spec ports weaken no check: `data-state` became `data-review-state` in view and specs together, a scroll was added before `toBeVisible`,
  and picks go through a helper. Texts and counts asserted are the same.
- Same in web, not a finding: an edit counts as unsaved only after the 250 ms wait and the server answer. Escape before that closes without
  asking.
