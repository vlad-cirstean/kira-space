# P962 review: packet D2 (environments, variable matrix, file form, unlock, secrets)

Branch `stream/p962-d`, tip `b9ee64c5`, base `3d5a7785`. Commits `4a6e192d`, `49c6fd88`, `53602392`, `eec5af02`, `5bf5d02a`, `885b5258`,
`17432ae5`, `dbd69c73`, `5f9a3467`. All findings state: open, except D2-2 (partly fixed on the chapter by `6f4b90a5`).
Files without a crate are `apps/kira-space-gpui/crates/kira-api/src/environments/`. Other crates are under `apps/kira-space-gpui/crates/`.
Web paths are under `packages/workbench/src/`. Lines are at the tip.

Counts: critical 1, important 8, minor 14.

Method: every D2 file read in full against its web twin. Key and focus flow read in the `gpui` 0.3.0 and `gpui-base` 1.1.0 sources. Reuse:
`primitives.md`, `families.ts`, `codegraph_explore`. Nothing compiled, no test or lint run: every failure below comes from reading.

## Critical

- **D2-1: Enter in a cell or row field also runs the grid's Enter. Describing a variable renames it in every file.** `table.rs:874-882,919-929`,
  `chord` `table.rs:705-722`, `commit_row_edit` `table.rs:631-659`.
  - Single-line `Input` propagates Enter (`gpui-base` `input/base/state.rs:2756`), so the next binding runs: `GridEdit` of the cell round the field.
    On the name cell `chord` maps it to `GridRename`.
  - Describe `host`, type `deprecated`, Enter. The commit is spawned with the text. Before it runs, the deferred menu item replaces `row_edit`
    with a new one in mode `Rename`. `commit_row_edit` takes that one: it sends `rename` `host` to `deprecated` for every holder. Requests with
    `{{host}}` break, the description is lost.
  - Secret cell: value is sent, then an empty secret field opens again.
  - Any field with unchanged text: Enter cancels, then the field opens again. Enter can never close it.
  - Enter on a focused button inside a cell (lock, eye, replace, set) runs the grid's edit or rename, not the button.
  - F2 in an open field starts a rename and drops the typed text. Mod+C without a selection copies the cell's saved value.
  - Web: `if (e.target !== e.currentTarget) return` (`environments/EnvironmentsMatrix.vue:286`).
  - Not seen by specs: they check the calls, not that the field closes. `describe and share` checks its first call only at its end, and is
    pending with cause "submenu focus". That cause is at most half of it.
  - Fix: `cell_key` and `chord` act only when the cell's own focus handle `is_focused`; else propagate. Fix D2-3 too: it is what turns a
    reopened field into a wrong write. Add to the spec: after Enter the field is gone and call 1 is `describe`.

## Important

- **D2-2: open bug, typing in the environment name never reaches the draft.** `dialog.rs:338-381` (`apply_model`), called from `set_model`
  `:307-321`, subscription `:179-184`.
  - Cause: the text does reach `set_model`. The tip sends a `Form` call per key. The driver types key by key, so call 1 carries `"S"`. The mock
    knows only `Staging EU` and answers `E_FIXTURE_MISS`. The `Err` arm sets `apply_again = false` and returns, so the text typed meanwhile is
    never sent. Draft stays clean, Save disabled. Explains the three pending tests of `api-variables-form`.
  - Chapter commit `6f4b90a5` adds the 250 ms debounce of the web. That removes the trigger.
  - Still open there: the `Err` arm. A call fails while the user types on or presses Save: newer text and `save_after` are dropped. With the
    debounce this needs typing during a slow call that then fails. Fix: on `Err`, run again when `apply_again` was set.
  - Also open there: `discard`, `refetch` and `show_section` do not cancel or flush `apply` (see D2-9).
- **D2-3: a commit finds its cell by what is open when it runs, not by its own target.** `cells.rs:93-101,111-130`, `table.rs:614-659`,
  `view.rs:81-123`.
  - `inline_field` spawns the commit with the text only. `commit_plain` takes `self.editing`, whatever that is by then. If another field opened
    between Enter or blur and the task, the value of cell A goes to environment B, or a description becomes a name (D2-1).
  - `begin_cell` and `begin_row_edit` also drop an open field without a commit if they run before its blur is drawn: typed text or secret is lost
    silently. Web commits on blur.
  - Fix: put owner id, name and mode in the closure; clear `editing` only if it is still that field; commit the open field before opening another.
- **D2-4: after Save, the dialog goes back to the old text and old hash until the file is read again.** `dialog.rs:235-249` (`load`), `:408-427`
  (`write`), `kira-core/src/behaviour/draft.rs:66-71`.
  - `load` runs on every notify. After a save the draft is clean, but the query still holds the old answer (`invalidate` keeps it), so `follow` puts
    the old text and hash back.
  - Failure: save a rename, form shows the old name. Edit in that window: the edit is made on the old text, next Save gives `E_CONFLICT`, and
    Overwrite writes the old text plus the new edit. First save is lost. If the read fails, it stays so. Reload (`refetch` with `keep` false) has the
    same step back.
  - Web writes the save's answer into the cache first and follows only a changed source. Fix: `client::set` the returned `ApiFileDetail` before
    `refresh`, in `write` and in `refetch`.
- **D2-5: "Add variable" does nothing with one collection and no environment.** `view.rs:275-278,629-642,746-748`.
  - `empty` is true, so the table with the new-row field is not drawn; both Add buttons focus a field that is not on screen.
  - Failure: new user, one collection: no first default variable can be added until an environment exists. Web shows the table once adding started.
  - Fix: a `started_adding` flag in `empty`.
- **D2-6: every render rebuilds the whole matrix and draws every row.** `view.rs:206-208,745`, `data.rs:143-191`, `cells.rs:285-288`,
  `kira-studio/src/environments/matrix.rs:58-86`.
  - Each keystroke in any field and each notify clones every variable of every owner, resolves the set again and builds rows by columns cells. The
    open secret field builds the matrix a second time. Same class as D1-5 and C1-4. Web memoises.
  - Failure: 20 environments with 200 variables: 4,000 variable clones and 4,000 cells per key.
  - Fix: keep the matrix until a query, the access list or the picked collection changes.
- **D2-7: duplication: config-file dialog, draft logic and form rules exist twice.** `dialog.rs` and
  `kira-studio/src/environments/config_form.rs` against `kira-connect/src/file_dialog.rs` and `config_form.rs` on `stream/p962-c`.
  - Same port of `config/useConfigFormDraft.ts` and `config/configForm.ts`: decode, apply queue, save after apply, problem claims, refetch, discard.
    Bugs D2-2 and D2-4 are bugs of this copy; the C copy has its own `applied`, `adopt_saved`. F3 would add a third.
  - `lint:dup` cannot see it until both branches are joined. Blocks the later of the two merges.
  - Fix: one owner in `kira-core` (or `kira-studio` for the pure part): `FormDraft` over `GuardedDraft` with the `Form` call as a closure, plus
    `config_form`. Requests in `requests-P962-helper.md` are open. Add a `primitives.md` row.
- **D2-8: duplication: one-model dialog host.** `dialog.rs:57-110` against `kira-data/src/console/schema_dialog.rs:38-90`. Three clone pairs in
  `lint:dup`. Generic `DialogHost` in `kira-core`, already requested. Not a reason to hold D alone.
- **D2-23: two ported specs check an attribute the web app does not have.** `apps/kira-space/tests/ui/studio/api-variables-form.spec.ts:222`,
  `api-config-files.spec.ts:126`.
  - `data-state=on` on `api-tab-yaml` became `aria-selected=true`. On the web the tab is a `SecondaryTabs` item: `ToggleGroupItem` of `reka-ui`
    2.12.0 sets `aria-pressed` and `data-state`, never `aria-selected`.
  - Failure: both tests go red on the web driver (H3 step 4, CI).
  - Fix: restore `data-state=on` in the specs; mark the GPUI tab with `.data("state", "on" or "off")`.

## Minor

- **D2-9** `dialog.rs:252-280,338-381,430-482`. Decode, apply, discard and reload have no common order; web queues them in one promise chain. An apply
  answer that lands after Discard makes the draft dirty again with the dropped edit. One that lands after YAML typing replaces the YAML text. Fix: a
  sequence number, raised by discard, reload and YAML edits.
- **D2-10** `secrets.rs:78-134`. The answer of a save is not tied to its target. Save A, close, open B: A's success closes B and clears its typed text;
  A's error shows under B; B cannot save while A runs.
- **D2-11** `history.rs:43-68`. No check that the answer is still wanted; web compares `variableId`. Open history of A, then B: a late answer of A
  shows A's values, and the user believes they are B's.
- **D2-12** `reveal.rs:97-117`, `cells.rs:133-185`. Reveal a secret, replace it: the cell goes on showing the old plaintext as the current value, up to
  5 minutes. Web has `forgetRevealed` but never calls it, so it does the same. Drop the key in `commit_secret`, `paste_into`, `clear_cell`.
- **D2-13** `cells.rs:76-81`. A secret field commits on any blur. Tab to its own eye saves the half-typed secret and closes the field.
- **D2-14** `reveal.rs:156`. `revealed` with no value shows as an empty visible value; web shows nothing.
- **D2-15** `dialog.rs:1184-1193`. No `form.submit` chord and no printed shortcut on Save; web has both (`config/ConfigFileDialog.vue`). Shared
  `Chord` setter exists, see `kira-shell/src/prompts/pairing.rs:164`.
- **D2-16** `dialog.rs` body. No loading state and no Retry when the file read fails; tabs are click-only, not reachable by keyboard; inputs do not
  get the invalid flag.
- **D2-17** `data.rs:22-39`. Every push and write clears three services, once per subscriber (view, problems strip, status item, dialog, each window).
  Web refreshes by kind of change.
- **D2-18** `table.rs:661-665`. `set_active` refreshes before the write is answered: the read can win and show the old active environment until the
  push comes.
- **D2-19** `status.rs:60-63`. A failed environment switch from the status bar is dropped without a word. The user sends requests to the old one.
- **D2-20** `data.rs:131`, `view.rs:70`. `subscriptions` grows with each owner ever shown, `focus` with each name; neither is pruned.
- **D2-21** `table.rs:733-760,1005-1020`, `cells.rs`. Missing against web: placeholders of new variable, new environment and empty default; tooltips
  for inherited, overridden, shared and make active. Active environment is a pressed button, web a radio.
- **D2-22** `kira-studio/src/environments` `config_form` and the matrix have no `primitives.md` row. Row comes with the D2-7 move.

## Safety check

- Edit saved to the wrong place: D2-1 and D2-3. Each edit names its owner; a file dialog keeps one file for its life.
- Reveal state: keyed by variable id, one map per view, so nothing leaks between rows, environments, tabs or windows. History reveals are cleared on
  open and close. Expiry 5 minutes. Copy as curl shares nothing with it.
- Clipboard: copy is disabled for secret cells and `run_shortcut` honours that; a masked input does not copy.
- Marks: the `record` feature keeps values of masked inputs in the test host only. Without it `mark` is the element itself.
- Logs and errors: no log call sees arguments or values. Errors carry backend text.
- Memory: secret calls use `client::call`, never the query cache. Typed text in a plain `String` is dropped, not wiped; same as the web.
- Unlock asks first and sends `confirmed` only after the answer.

## D1 findings

- Fixed, by reading: D1-2, D1-3, D1-4, D1-5, D1-7, D1-8, D1-9, D1-12, D1-13, D1-14, D1-15, D1-17. D1-6 done by the move to `tree_scope` and `row_shell`.
- Rest of D1-3: rename of a row hidden by the search waits, and opens by itself when the search is cleared, unless another row was picked. Harmless.
- Open as declared: D1-10 (`auto_scroll`), D1-11, D1-16 (D3). D1-1 is the owner's; not checked here.
- Move onto the shared seam loses nothing found. Sticky band stays a request.

## Specs

- No check weakened, but two moved to an attribute the web lacks (D2-23).
- `api-collection-skipped` only gains a fixture. New mock defaults cover `apiConfigView` and `apiConfigAgentAccess`; they hide no edit call.
- Gap: no spec proves that a field closes after Enter, that a second save works, or that a first default variable can be added (D2-1, D2-4, D2-5).
