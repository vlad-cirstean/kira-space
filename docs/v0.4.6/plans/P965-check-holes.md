# P965: Closing the holes in the goal 3 checks

Ask: close the holes named in `P965-goals-audit.md`, "Third pass", "Holes in the goal 3 checks": hand-built forms,
dialogs and lists that pass today. Plan only. Implementation starts after the screen fixes land.

Measured at `989cdadc33` with throwaway scripts that call the repo's own `extractUnits`, `loadCrates` and `fileImports`.
No build, no tests. Paths omit `kira-<crate>/src/`. "Hits" are what the rule flags today, false ones included.
"In work" means `stream/p965-ade2`, read at `224b69fa00`, not landed. Its line numbers differ.

## 1. Verdict

- Holes close with 11 new per-site kinds, 5 changed families and 7 families removed. Each hit list below is short enough to read by eye.
- Three holes stay open on purpose: `.children(rows.map(..))`, `spinner` beside words, tone held in a variable. Section 5 says why.
- Largest cause: one function counts once per family, and whole-file rules clear every dialog in a file. Per-site kinds fix both.
- Some hits are legitimate for good: graph, approvals matrix, composers. They need names in the code, not baseline room. Section 4 lists them.

## 2. Where each rule lives

- One token or name on masked or raw function text: a family in `scripts/dedup/families.ts`.
- Reads structure (a chain, a call's arguments, a dialog's reach, a resolved import): a new `scripts/checks/gpuiBlocks.ts`.
  Its sites join those of `gpuiStyle.ts` as new `Kind` values, in the same per-crate baseline and printed the same way.
  Scope: screen crates, app, `kira-core`, `kira-review`. Widget owners, examples, harness and test host stay out.
- `scripts/checks/gpuiBlocks.ts` does not make a second runner, baseline or parser. It exports `blockSites(crates)`.

New baseline entries start at the count measured on landing day, less named exceptions, then only go down.
A kind with 0 hits needs no entry: a missing metric already counts as 0.

## 3. Rules

### Forms and dialogs

**R1. Library control by import.** Kind `library`. Replaces families `library-switch` and `library-tooltip`.

- Hole: `Checkbox::new`, `Radio::new`, `NumberInput::new`, `Button::new`, `Switch::new` with no chained `.on_click`; library
  `open_dialog`, `Dialog::new`, sheets, popovers; `v_virtual_list`.
- Pattern: any `gpui_component::` path outside an allowlist, in `use` items and inline paths. Allowlist: `init`, `h_flex`, `v_flex`,
  `IndexPath`, `ActiveTheme`, `diff::DiffSide`, `searchable_list::SearchableVec`, state and event types and actions of `input`, `select` and
  `date_picker`. A kind, not a family: imports sit outside functions, and each name should count.
- Also bans importing the traits that carry `open_dialog`. The bare method name is no signal: 6 matches, all local methods.
- False-positive risk: low. An alias is still seen, since the import path is read. A new harmless type needs one allowlist line.
- Hits 6: ade `plan/pr_tip.rs:12`, `plan/tip.rs:14` (`Tooltip`); git `list.rs:15`, `review_commits.rs:21` twice, `view.rs:18`.
- Owner: ade both tooltips. Git `review_commits.rs`; `list.rs` and `view.rs` are the graph, exception.

**R2. Dialog with a form and no `submits`, per dialog.** Kind `form-submit`. Replaces family `gpui-form-submit`.

- Hole: one `submits` clears the file; fields in another file are unseen; `kira-core` is out of scope.
- Method: root is each `framed(` call. Follow same-crate callees to depth 4, and `render` of `Entity<T>` fields the root draws.
  A helper that returns `Dialog` is judged at its callers, with every wrapper the caller puts round the result.
  Report when a control is in reach and neither `submits` nor `chorded` is.
- False-positive risk: medium, from reach. Two traps met while measuring: `.dialog(` is also a getter, and a page render that opens a
  dialog is no dialog. Bound receivers, and take roots only from `framed(`. In work `port.rs` passes the dialog to a `chorded` method of its own:
  the first draft of the script missed that and reported two false hits. This form needs a fixture.
- Hits 5 of 40 dialogs: ade `launch.rs:523`, `plan/ask.rs:532`, `port.rs:438`, `port.rs:648`; connect `credentials_dialog.rs:103`,
  whose form is `paste_panel.rs:210`. False hit data `grid.rs` goes away.
- Not caught: shell `settings/mod.rs:452`. Its panes sit in a list of views. The web dialog has no chord either.
- Owner: ade, all four fixed in work. Connect decides with the owner, see section 8.

**R3. Hand primary button in a form.** Kind `hand-submit`. Replaces family `gpui-dialog-primary`.

- Hole: the family wants the word `footer` in the same function; `kira-core` is out of scope; popover forms are unseen.
- Method, two parts. (a) `ButtonVariant::DialogPrimary` or `DialogDanger` in reach of a dialog or popover root of R2 that holds a control,
  or in reach of a `framed(` root in `kira-core`. (b) `primary_button(` in reach of a dialog that also calls `submits`: the seam for that
  is `SubmitFooter` or `submit_footer_without_chip`.
- False-positive risk: low for (b). Medium for (a): 41 uses of the variant exist, most are plain verb buttons in panels. Reach from
  `framed(` and `point_popover(` roots keeps those out.
- Hits (a) 4: connect `file_form.rs:361`, `paste_panel.rs:401`; core `view/update.rs:201`; ade `plan/add.rs:530`.
- Hits (b) 8: core `restore/dialog.rs:177`, `view/agent_start.rs:311`; connect `datagrip.rs:606`, `filters_dialog.rs:612`,
  `mcp_settings/rule_dialog.rs:425`, `new_dialog.rs:262`; ops `automations/target.rs:171`; shell `settings/hosts.rs:662`.
  Core `view/config_secrets.rs:379` is a ninth: `submits` sits in its caller `entry`. The final script must follow callers here as in R2.
- In work adds three to (b): ade `launch.rs:525`, `plan/ask.rs:512` and `port.rs:447` now pair `submits` with `primary_button`.
- Owner: core 4, connect 6, ops 1, shell 1, ade 1 plus 3 on landing. `view/boot_failure.rs:66` is a window, not a dialog, so not flagged.
  Connect `file_form.rs` is a save bar in a window tab or dialog: move to `SaveFooter`, extend it if the slot does not fit.

**R4. Label set by hand over or beside a control.** Kind `hand-label`. Replaces family `gpui-hand-field`.

- Hole: `muted` label, control and error line without `field`.
- Method: in one container chain, a quiet or plain text child followed directly by a child that is a form control or a wrapper of
  one, with no `field(` round it. Text helpers: `text`, `data_text`, `muted*`, `subtle`, `hint`, `medium_of`. Controls: the `forms` builders.
  A control held in a `let` is looked up in the same function.
- False-positive risk: medium. Toolbars put words beside a box. `toolbar()` and `panel()` containers are skipped.
- Hits 5: core `view/config_secrets.rs:357`; ops `repo_file/refs.rs:334`; shell `approvals/panels.rs:163`; ade `plan/jump.rs:148` (a history bar,
  use `toolbar`); api `environments/dialog.rs:782` (false: a hint over a checkbox with its own label, so `hint` before `form_checkbox` is allowed).
- Known false hit of the old family, api `environments/dialog.rs:418`, is a wrapper that calls `field`. The new method does not flag it.
- Owner: core, ops, shell, ade one each.

**R5. Form control with no `field` in a dialog or popover.** Kind `bare-control`. New.

- Hole: same as R4, where the label is only an accessible name or stands further away.
- Method: in the function that builds the dialog or popover, or one it calls in the same file, a `form_input`, `form_textarea`, `form_select`,
  `form_radio_group`, `secret_input`, `number_stepper` or `tags_input` that ends in `.child(` or `.body(` and never in `field(..)`.
  Controls passed to a helper whose body calls `field(` are fine. `search_field`, pickers and `date_field` are out.
- False-positive risk: highest of the set. A lone box, a filter box and a prompt need no visible label in the web either.
  Without the bounds above it gives 38 dialog and 23 popover sites, mostly noise.
- Hits 22, read one by one:
  - Real, 9: ade `launch.rs:480`, `launch.rs:485`, `plan/ask.rs:487`; data `keyvalue/edit.rs:502`, `519`, `528`, `objects.rs:290`, `292`; ops
    `automations/run_dialog.rs:340`.
  - Lone box, the dialog or popover title is its label, 6: ade `links.rs:1068`, `plan/edit.rs:378`; data `celleditor/timestamp.rs:210`; review-window
    `review/submit.rs:331`; shell `prompts/git_credential.rs:116`, `128`.
  - Table cell or filter box, 2: api `request/popover.rs:532`; data `grid/columns.rs:265` (use `search_field`).
  - False, the control reaches `field` through a wrapper or a `let`, 5: api `environments/dialog.rs:463`, `471`, `697`, `700`; connect
    `mcp_settings/rule_dialog.rs:264`. The final script resolves `let` and method wrappers, as R4 does. That leaves 17.
- Real sites must first be compared with the web: where the web shows no label, give `field` a hidden label, do not add a visible one.
- Land this one last, and only if the false five are gone. Else keep R4 and drop R5.
- Owner: data 6 (5 real, columns), ade 3, ops 1. Lone boxes are exceptions by function.

**R6. Mod+Enter by hand.** Family `gpui-submit-chord`, widened.

- Hole: `modifiers.platform` or `modifiers.control` in place of `.secondary`; `kira-core` out of scope.
- Pattern: `"enter"` and `modifiers.(platform|control)` in one condition or match guard, either order, beside the present pattern.
  `notIn` names two owner files, `view/chord.rs` and `view/dialog_host.rs`, not all of `kira-core`.
- False-positive risk: low once both parts share a condition. Over a whole function it wrongly flags ade `links.rs:381`, a paste chord.
- Hits: 0 new. The present 4 stay: ade `activity.rs:722`, `links.rs:936`; review `review/thread.rs:301`; data `celleditor/view.rs:634`.
- Owner: none now. Three are chat composers' keys, exceptions. Data `celleditor/view.rs` is an editor's apply key: data reads it against `submits`.

**R7. Overlay by hand.** Kind `hand-overlay`. New.

- Hole: `deferred(anchored())` popovers; a modal on `scrim()`.
- Method: outside `kira-ui`, `.floating_surface()`, `.dialog_surface()`, `scrim(`, or `deferred(` and `anchored(` resolved to a `gpui` import.
  Name alone fails: api `http/dialogs.rs:762` has its own `deferred`. `.occlude()` is no signal, 6 honest uses.
- False-positive risk: low.
- Hits 3 at 2 places: git `search_box.rs:599`, `602`; shell `prompts/mod.rs:314` (the corner stack over a scrim, exception).
- Owner: git, move to `point_popover` inline or the suggestion list of `overlay`.

**R8. `kira-core` in scope of the dialog families.** Families `gpui-raw-dialog`, `gpui-confirm`: `notIn` names the owner file only
(`view/dialog_host.rs`, `view/confirm.rs`). Hits 0: the one raw `dialog(` is `framed` itself, and both `.confirm.update` lines are tests.
R2, R3, R6 and R9 widen the same way. Risk: none seen.

### Failures and waiting

**R9. Error words by hand.** Kind `error-words`. Replaces family `gpui-toned-error`.

- Hole: `.text_color(colours::ERROR..)`, `note(Tone::Error, ..)`, `remark`, `toned_of`, `note_of`, `inked*(colours::ERROR..)`, a path such as
  `kira_ui::controls::Tone::Error`.
- Pattern: any of those helpers with a literal error tone or colour, in screens and `kira-core`. `failure_words` is the sanctioned form.
- False-positive risk: medium. A count badge or a deleted diff line is red without being an error message.
- Hits 17. Tone, 16: ade `activity/audit.rs:106`, `agents.rs:284`, `host_ops.rs:83`, `launch.rs:504`, `links.rs:1053`, `plan/add.rs:702`,
  `plan/add_link.rs:217`, `plan/edit.rs:402`, `port.rs:489`, `workflows.rs:248`; ops `automations/file_dialog.rs:389` (a count),
  `automations/outcome.rs:236` (log tail), `automations/side.rs:1324`; review-window `review/agent.rs:287`, `review/mod.rs:53`,
  `review/removed.rs:203` (deleted lines). Colour, 1: connect `panel.rs:254`.
- The present family sees 12 of these. New: ops `side.rs`, the three in review-window, connect `panel.rs`.
- Owner: ade 10, of which 9 are fixed in work and `agents.rs:284` is left. Ops: `outcome.rs` and `side.rs` to `failure_words`, `file_dialog.rs` to a
  `badge`. Review-window: `agent.rs` to `error_alert`, `mod.rs` to `failure_words`, `removed.rs` to `inked` with the diff's own colour. Connect to
  `failure_words` per row.
- Moving to `failure_words` must not become the way round the rule. Count its calls too, kind `failure-words`. Hits 3: shell
  `operations/detail.rs:171`, `513`, `settings/hosts.rs:326`. All right today; a rise asks for a look.

**R10. Loading words by hand.** Kind `loading-words`. New.

- Hole: `spinner` plus `muted` as a loading state.
- Method: a quiet text helper whose argument reads a message named `*_LOADING`, outside `inline_state`, `query_state` and `spinner_line`.
- False-positive risk: low by message name, at the price of missing states whose words are named otherwise.
- Hits 2: ops `docker/stats.rs:94`; review-window `review/sync.rs:318`. The two others with a `*_LOADING` message, git `search_box.rs:553` and ops
  `docker/common.rs:426`, already draw `inline_state` and pass.
- Owner: ops to `inline_state`; review-window to the pending look of `fetch_button`, or `inline_state`.

### Lists

**R11. Press by hand, per site.** Kind `hand-press`. Family `gpui-hand-press` stays for the widget crates only.

- Hole: `div().id().on_mouse_down(Left)` as a row; a second press in a counted function; look set on a `pressable` in a later statement;
  `row_focus_fill(pressable(..))`; public helpers `row_press`, `pick_row`, `row_surface` hiding a hand row.
- Pattern, each occurrence one site: `.on_click(`; `.on_mouse_down(MouseButton::Left` unless its body only stops propagation; `pressable(`;
  `row_press(`; `row_focus_fill(`. This makes the later-statement hole moot: a screen has no reason to call `pressable` at all.
  Family `gpui-hand-row` goes, since each of its hits is a `pressable(` here.
- `pick_row`, `row_shell`, `row_surface` and `row_box` are fine alone: 10 honest tree rows call them. One in a function with a hand press is
  already reported by the press.
- False-positive risk: low. Pointer work that is no press (drag, focus on click) needs a named exception.
- Hits 25:
  - `.on_click` 11: ade `links.rs:1121`, `plan/card.rs:238`, `plan/family.rs:68`, `plan/row.rs:537`, `plan/shell.rs:265`; git `list.rs:310`,
    `search_box.rs:453`; ops `automations/side.rs:1375`, `1380`; shell `approvals/kinds.rs:2950`, `3152`.
  - Left button 5: core `view/window_drag.rs:21`, `31`; git `list.rs:306`; shell `approvals/kinds.rs:2944`, `3145`.
  - `pressable` 7: ade `automations.rs:166`, `forward.rs:207`, `plan.rs:970`, `plan/branches.rs:257`, `plan/day.rs:185`, `plan/later.rs:214`; shell
    `approvals/kinds.rs:3198`.
  - `row_press`, `row_focus_fill` 2: data `doc_list.rs:479` (head of a `virtual_list` row); git `review_commits.rs:544`.
- Owner: ade 11. In work leaves 6: `links.rs:1121`, `plan/card.rs:238`, `plan/day.rs:184`, `plan/family.rs:104`, `plan/later.rs:214`, `plan/row.rs:537`.
  Git: `search_box.rs`, `review_commits.rs`. Ops: `side.rs`, 1375 only stops propagation, so ignore that form too and one is left.
  Data: exception, or a `row_press` option on `virtual_list`. The rest are exceptions.

**R12. List drawn by the library.** Kind `raw-list`. New.

- Hole: `uniform_list`, `gpui::list`, and `v_virtual_list`.
- Method: calls of those names resolved through the file's imports, so a local `list` binding is free.
- False-positive risk: low.
- Hits 4: api `grpc/response.rs:328`; shell `operations/detail.rs:670`; git `list.rs:163`, `review_commits.rs:310`.
- Owner: git `review_commits.rs` to `virtual_list`. Api and shell use `gpui::list` for rows measured as they draw. `virtual_list` has `row_heights` but
  no measured rows. Their owners first try `row_heights`; if heights cannot be known, a measured mode goes into `virtual_list`, never a third list.
  Git `list.rs` is the graph, exception.

**R13. List keys by name.** Family `gpui-list-key-arms`, pattern replaced.

- Hole: `key == "up"`, or a name held in a const.
- Pattern: a string `up`, `down`, `home`, `end`, `pageup` or `pagedown` in a function that reads `keystroke` or `.key`, and any
  `const _: &str` with one of those values. The function test drops the false hits of today: ops `automations/preview.rs:151`, git-state
  `graph_stream.rs:138`, harness, test host, and shell `size_after_key`.
- False-positive risk: low.
- Hits 7 functions, 22 strings: ade `links.rs:381` `link_key`, `plan/later.rs:162` `shelf_row`; api `environments/table.rs:735` `cell_key`,
  `panel.rs:385` `key_down`; git `search_box.rs:218` `on_key`, `view.rs:1393` `on_key`; shell `approvals/kinds.rs:3091` `row`. Consts: 0.
  The family counts 11 today, 5 of them false; shell `row` is new.
- Owner: ade both. Api `panel.rs` only grows a selection with Shift: move that into `tree_scope`, or name it. The search box already sends keys to the shared
  cursor, exception. Others are exceptions.

## 4. Named exceptions

- Today: written nowhere, held up by baseline room. A fix elsewhere then hides a new copy.
- Add `EXCEPTIONS` to `gpuiBlocks.ts`: kind or family, `file#function`, one short reason. A family reads it by its id. By function, not by line.
- An entry that matches nothing fails the check, so the list cannot rot.
- An exception takes its hits out of the count. Adding one is a visible diff for review.

First entries:

- Git graph rows and keys: `list.rs#commit_row`, `list.rs#commit_list`, `view.rs#on_key`, and `list.rs#use`, `view.rs#use` for imports. Canvas-aligned rows.
- Approvals matrix: `approvals/kinds.rs#header`, `#row`. Cells and row grip, not a list.
- Api environment matrix keys: `environments/table.rs#cell_key`.
- Composers' submit keys: ade `activity.rs#editor_box`, `links.rs#link_row`; review `review/thread.rs#keys`.
- Window drag: core `view/window_drag.rs#window_drag`. Search keys: git `search_box.rs#on_key`. Corner stack: shell `prompts/mod.rs#render`.
- Lone boxes of R5, if R5 lands.

## 5. Holes left open

- `.children(rows.map(..))`: not measured, and not proposed. It is the ordinary way to draw badges, cells and sections. A hand row inside it
  shows as own look (`look`), and as `hand-press` once it can be pressed. An unpressable hand row costs only look.
- `spinner(` beside words. 7 calls, all busy marks inside a row or bar: core `restore/dialog.rs:264`, `view/run_state.rs:76`; git
  `review_comments_pane.rs:67`, `toolbar.rs:532`; ops `automations/side.rs:1261`, `docker/overview.rs:489`, `docker/panel.rs:778`. R10 takes the part that can be told apart.
- Tone in a variable: 1 match, core `view/run_state.rs:69`, a state word and honest. A rule would only find those.
- Goal 2 integer forms are outside this ask. Checked quickly: `px(320 as f32)`, `Pixels::from(320u32)`, `split(260, ..)`, `.diameter(13)`, `w_1_2()` and
  `w_1_3()` have 0 uses in screens. If wanted, add them to `typedNumbers` in `gpuiStyle.ts`. Casts of data (`px(saved.top as f32)`) must stay free.

## 6. Reuse search

Primitives table (`docs/architecture/primitives.md`), rows read:

- "Window dialog frame", "Dialog footer button", "Dialog form submit", "One-model dialog host", "Prompt chords": owners the messages of R2, R3, R6 and R8 name.
- "Form field", "Text box, text area, select", "Text inputs, …": R1, R4, R5. "Error text", "Error line": R9. "Loading, failed and empty read states": R10.
- "Row of a list that is no tree", "Row look of a list", "Keyboard list, tree and reorder", "List keys by name": R11 to R13.
- "Dialog, confirm, … popover at a point", "Overlay layers", "Popover footer": R3, R7.

`codegraph_explore`, on the owners and on the check code:

- `submits`, `SubmitFooter`, `primary_button`, `field`, `field_error`, `failure_words`, `error_alert`, `virtual_list`, `list_row`, `pressable`, `row_press`, `pick_row`,
  `point_popover`, `popover_footer`, `query_state`. Every rule has an owner to point at. `primary_button`: 10 callers, `SubmitFooter`: 6, `field`: 52, `list_row`: 22,
  `point_popover`: 32. `popover_footer` has one screen caller, connect `panel.rs`, so popover forms need moving, not a new part.
- `matchFamilies`, `extractUnits`, `runRatchet`, `loadCrates`, `fileImports`, `laterLinks`, `restyledCalls`, `Site`, `metricKey`.

Families checked in `scripts/dedup/families.ts`: `gpui-form-submit`, `gpui-hand-field`, `gpui-dialog-primary`, `gpui-raw-dialog`, `gpui-confirm`, `gpui-submit-chord`,
`gpui-raw-control`, `gpui-toned-error`, `gpui-query-state`, `gpui-hand-press`, `gpui-hand-row`, `gpui-list-keys`, `gpui-list-key-arms`, `gpui-row-menu`, `library-switch`,
`library-tooltip`.

What is extended, what is new:

- Masking, chains, closing brackets: `gpuiSource.ts`. Imports: `fileImports` of `gpuiShare.ts`. Ratchet and baseline: `gpuiStyle.ts`. All reused as they are.
- New: `gpuiBlocks.ts`, with one helper, call reach inside a crate. Why no existing seam fits: a family sees one function or one whole file and cannot tell two
  dialogs in a file apart. CodeGraph has call paths, but its index is absent in CI, as the head of `families.ts` states.
- Declined: a Rust parser (`syn`, tree-sitter) for reach. The present masker and `extractUnits` were enough for the lists above. Take a parser only if R5 stays noisy.
- `gpui-query-state` stays as is. R10 covers words, that family covers matches on the read state.

## 7. Order, files, tests

Start only after `stream/p965-ade2` and the open screen fixes land. Measure again first: ade numbers above will be old.

1. `EXCEPTIONS`, `gpuiBlocks.ts` with reach, per-site kinds in `gpuiStyle.ts`. R1, R7, R8, R11, R12, R13.
2. R2, R3, R6, R9, R10. Delete replaced families and their baseline entries in the same commit.
3. R4, then R5 if its false five are gone.
4. Site fixes by owner. Each lowers the baseline in its own commit.

One writer for steps 1 to 3: they share `families.ts`, `gpuiStyle.ts` and one baseline. Step 4 splits by crate:
git and review; data, api and connect; ops, core, shell and ade.
`kira-core` changes to `SaveFooter` or `SubmitFooter` land before their callers.

Docs in the same commits: guard column of the primitives rows above, for each family replaced by a kind. The docs check fails on a row that names an unknown
family, so rows of a deleted family show `-` and name the kind in the text.

Own tests: `scripts/checks/gpuiStyle.spec.ts` and `scripts/dedup/families.spec.ts`. One failing and one passing fixture per hole. Must include:

- two dialogs in one file, one with `submits`; fields in another file; a `Dialog` helper wrapped by its caller, also through a method;
- `use gpui_component::checkbox::Checkbox as Box`; a local `list` and a local `deferred`;
- two presses in one function; a press that only stops propagation; look added to a `pressable` one statement later;
- `key == "up"`, a const `"up"`, and `"end"` in a function that reads no key;
- a stale exception.

Own crates: none for steps 1 to 3. Extra wave-gate item: `bun scripts/checks/gpuiStyle.ts` with the lowered baseline.

## 8. Open for the owner

- Connect `credentials_dialog.rs:103`: the paste form has its own Apply inside the panel. Give the dialog a submit footer, or name it?
- Shell `settings/mod.rs:452`: many fields, no Mod+Enter, same as the web. Proposal: leave it.
- Ade `plan/later.rs:214`: row waits on an earlier decision. It stays a counted hit until then.
- R5: worth its noise, or is R4 enough? Proposal: try it, drop it if more than 3 false hits remain.
