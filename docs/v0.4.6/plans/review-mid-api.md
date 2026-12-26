# Mid review: kira-api and kira-connect

Diff base `e7c1453fb3`, pinned tip `8b327c9d12`. Scope: `apps/kira-space-gpui/crates/{kira-api,kira-connect}`, 70 files,
+3556 -4406. Line numbers are at the pinned tip; paths are under `apps/kira-space-gpui/crates/`. Read only: nothing was
built, linted or run, so every failure below comes from reading source. Later commits on the chapter branch, up to
`e6af90d484`, fix none of these.

Reuse checked against `docs/architecture/primitives.md`, `scripts/dedup/families.ts` and `codegraph_explore`.

Count: 0 high, 3 medium, 8 low.

## Medium

### M1. A refused action has already sent its call

`kira-connect/src/file_dialog.rs:667-681` (`duplicate`). `Connections::duplicate` sends the call, then `lifecycle.run` checks
`pending`. The button (`file_form.rs:307-311`) is neither pending nor disabled while `lifecycle` runs.

Failure: a second press before the first answer sends a second duplicate. `run` refuses it and drops the task, which only
asks the backend to cancel. If the backend already wrote, a second copy of the connection exists and nothing says so.
`AsyncAction::run` takes a closure so that a refused run sends nothing.

Same shape, each behind a confirm or a pending button, so harder to reach:

- `file_dialog.rs:698-721` `delete`: sent while a duplicate or a re-read runs, then dropped with no error shown.
- `file_dialog.rs:723-741` `run_test`: also clears `tested` before the check.
- `kira-connect/src/privacy_tab.rs:691-702` `regenerate_key`.
- `kira-connect/src/mask_review.rs:179-184` refresh.

Was so at the base too. The web also sends twice on a double press.

Fix: build the call inside the `work` closure at all five sites. Give Duplicate `.pending(self.lifecycle.pending())` and
disable Delete meanwhile.

### M2. Closing a connection dialog mid-save can drop the typed secret

`kira-connect/src/file_dialog.rs:508-542` (`write`). The file save is not `held`, while duplicate, delete and the secret
flush (`:589`) are. `flush_secrets` runs only in the save's `done`, on a live view.

Failure: user types a new password, presses Save, then closes and confirms Discard before the answer. The view goes, the
call is dropped and cancelled. If the backend already wrote, the file names `${secret:...}` and the store never gets the
value. The connection then fails to log in. No error is logged. The web runs file and flush to the end.

`kira-api/src/environments/dialog.rs:286-303` has the same cancel through `config_draft::write`, with no secret behind it:
there only the outcome and the `refresh` are lost.

Fix: hold the write in `GuardedDraft::save` (`kira-core/src/behaviour/draft.rs:177`), which covers every config dialog. For
connections, take the typed secrets at press time and chain the flush inside the held work.

### M3. Copy as curl cannot retry a secret that stayed masked

`kira-api/src/http/dialogs.rs:928-954`. The dialog draws one button: Hide when any value is shown, else Reveal. The web
(`studio/api/CopyAsCurlDialog.vue`) draws Hide when any is shown and also Reveal while any is masked, and its reveal skips
names already shown.

Failure: request uses two secrets, user accepts the first prompt and cancels the second, or one value expires. Strip says
one secret is still hidden, yet no Reveal is offered. User must hide the first and pass both prompts again.
`show_secrets` (`:824`) starts with `hide_secrets`, so it cannot fill only the missing ones.

Reveal also has no pending state (web: `:pending`). A second press while a prompt is open forgets the first ticket and asks
again. Was so at the base too.

Fix: draw both buttons on the web's conditions, let `show_secrets` keep shown values and queue only `masked()`, and set
pending while `listing` or a reveal runs.

## Low

### L1. Passwords travel as plain `String`

- `kira-connect/src/paste_panel.rs:38,160-182`: `submit` takes the password out of `Secret` and passes `Option<String>`
  through a deferred closure (`Apply`) to `credentials_dialog.rs:63` `send`.
- `kira-connect/src/file_secrets.rs:157-163`: `typed` returns a plain copy of the typed password or URI. `typed_any`,
  `toggle_secret`, `typed_secret` and the draw path (`file_form.rs:638`) call it only for `is_some`, so each draw copies it.
- Generated wire args (`ApiSecretArgs`, `ConnectionSecretArgs`, `ConnectionsCredentialsArgs`, `RevealResult`) derive `Debug`
  with the value readable.

No leak found: no log, error or mark in either crate prints one, and `CallError::Encode` carries only serde's own text.
Failure is latent: one `{args:?}` or `{password:?}` prints the password. Breaks the rule that secrets stay in `Secret`.

Fix: `Apply` and `send` take `Option<Secret>`, opened only where wire args are built. `typed` returns `Option<Secret>`, with
a `has_typed` bool for the rest. Redacting `Debug` of the wire types belongs to the generator, outside these crates.

### L2. A secret typed while the flush runs is cleared

`kira-connect/src/file_dialog.rs:595-599` marks each sent kind `written`, and `sync_inputs` (`:846`) then empties the input
whatever it holds. Failure: text typed between Save and the answer vanishes unsaved. Window is short, and the web has the
same race. The script dialog (`kira-ops/src/automations/file_dialog.rs:259-263`) keeps text that changed.
Fix: mark `written` only when the input still equals what was sent.

### L3. Too-long paste notice has the wrong tone

`kira-connect/src/paste_panel.rs:378` draws `AlertVariant::Info`. Web `CredentialPastePanel.vue:152` uses `variant="warn"`.
Failure: a paste that was refused reads as a neutral hint. Fix: `AlertVariant::Warn`.

### L4. `write` hand-rolls `config_draft::write` (duplication)

`kira-connect/src/file_dialog.rs:508-542` passes the answer from the call to `done` through an `Rc<RefCell<Option<..>>>`.
`config_draft::write` does this with `landed` and `done`; the environments and script dialogs use it, and the primitives
row for the config form draft names it as owner. Failure: a fix to the shared write, such as M2's, misses this dialog.
Fix: call `config_draft::write`. `landed` seeds the query answer and returns the hash; `done` takes the source and flushes.

### L5. Hand-written answer tasks beside `answered` (duplication)

Each spawns, waits, updates the view and notifies, which is `answered` in `kira-core/src/behaviour/answer.rs`:

- `kira-api/src/ops.rs:70-89` `answer`
- `kira-api/src/ops.rs:330-364` `open_loaded`
- `kira-api/src/http/compare.rs:171-195` `fetch`
- `kira-api/src/request/history.rs:236-262` `await_written`

This diff moved `environments/actions.rs:34` to it and left these. No user-visible failure; four more copies to keep in step.
Fix: use `answered`. No guard family covers the pattern; add one if the shape can be matched.

### L6. Alert strip helper written twice (duplication)

`kira-api/src/grpc/response.rs:118-127` (`note`, `strip`) and the closures in `kira-api/src/http/response.rs:431-437` have the
same bodies. `http/response.rs:399-402` spells it out a third time. No user-visible failure.
Fix: one `strip(testid, variant, message)` in `kira-api/src/request/`, used by all three.

### L7. Variable name boxes are never dropped

`kira-api/src/environments/table.rs:966-978`, map at `environments/view.rs:90`. Each drawn row adds a `canvas` that clones its
name and writes its bounds into `name_cells` on every paint. Only the history popover (`environments/history.rs:50`) reads
one. Entries of renamed, deleted or filtered variables stay. Cost: one element and one string per drawn row per frame, plus
slow growth while the view lives. Small.
Fix: record only the row whose history is open, or drop names no longer listed.

### L8. `counted_segmented` takes a prefix yet fixes the count test id

`kira-api/src/http/pane.rs:388-401` has `group` and `prefix` parameters but always writes `http-request-pane-count`. It has one
caller, so nothing is wrong today. A second caller would give two controls the same ids.
Fix: inline it into its caller, or take the id as a parameter.

## By dimension

- Architecture and security: M1, M2, L1, L8. No secret found in a log, an error or a mark.
- Function against the web app: M1, M2, M3, L2, L3.
- Performance: L7 only. No regression found; history and header lists are drawn whole, as at the base.
- Duplication: L4, L5, L6. Most of the diff removes copies, by moving onto `kira_ui` parts, `AsyncAction`, `held` and
  `Reveals`.
