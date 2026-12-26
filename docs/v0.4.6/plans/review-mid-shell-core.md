# Mid-chapter review: kira-shell, kira-core, kira-app, kira-bench

Base `e7c1453fb3`, tip `8b327c9d12`. Paths below are relative to `apps/kira-space-gpui/crates/`.
Read from diff and source; nothing built, linted or run, so scenarios are traced, not reproduced.

Counts: 2 important, 5 nits.

Coverage:

- Read in full: diffs of `kira-core`, `kira-app`, `kira-bench`; in `kira-shell` the diffs of
  `agent_usage`, `approvals/`, `capture_window`, `config_sync/`, `host_indicator`, `notify`,
  `operations/`, `prepared_bar`, `prompts/git_credential`, `prompts/mod`, `prompts/pairing`.
- Skimmed only (added lines, filtered): `kira-shell` `prompts/typing`, `prompts/work.rs`, `restore/`,
  `running_ops`, `settings/*`, `status.rs`, `window.rs`. A clean result there is weak evidence.

## Important

### 1. Mod+Enter in a nested secret dialog runs the outer dialog's save

`kira-core/src/view/dialog_host.rs:190-218`, `kira-core/src/view/config_secrets.rs:268`.
`Submits` answers in the capture phase and stops propagation. GPUI 0.3.0 runs capture from the root
down (`window.rs:7301`), and a deferred dialog keeps its parent's place in the dispatch tree
(`window.rs:4699`). So with one `submits` dialog inside another, the outer one always answers.
Two places nest them:

- `ConfigSecrets` value dialog inside the automation file dialog (`kira-ops/src/automations/file_params.rs:559`,
  drawn at `file_dialog.rs:461`, outer `submits` at `file_dialog.rs:541`).
- API secret dialog (`kira-api/src/environments/secrets.rs:166`) inside the variables dialog
  (`environments/dialog.rs:910`, outer `submits` at `:996`). Mod+S goes to the outer one too.

Scenario: open an automation file, open a saved secret's value dialog, type value, press Mod+Enter.
File unchanged: outer `can_save` is false, so nothing happens and the secret is not saved. File
dirty: the file is written while the secret dialog still waits.

Fix: `Submits` answers only while its dialog is the top layer (`Dialog::top` already carries that),
and otherwise lets the event through. All three capture listeners need it: key, `Enter`, `Confirm`.

### 2. `Submits` has its own once-per-press latch, apart from the prompts' app-wide one

`kira-core/src/view/dialog_host.rs:178`, `kira-core/src/view/chord.rs:19-42`. Both files carry the same
recipe: X11 repeat, macOS exception, release on key-up and on modifiers. `chord.rs` keeps the latch
app-wide because "the next prompt may be another view". `Submits` keeps it per drawn dialog, so it
dies with the dialog and `chorded` never sees it.

Scenario (X11, where a repeat arrives as a fresh press): user holds Mod+Enter in a `submits` dialog.
It submits and closes. An approval waiting behind the typing gate opens as focus leaves the text
field, and the next repeat approves it unread. Same for a second `submits` dialog that takes over, and,
once finding 1 is fixed, for the outer dialog behind a secret dialog.
Reverse case: submit moves focus elsewhere while the dialog stays, key-up lands there, `spent` stays
true and the next Mod+Enter in that dialog is swallowed.

Fix: one latch. Export mark and release from `chord.rs`, use them in `Submits` and `submit_action`,
drop the keyed state. An app-level key-up observer for release also closes the reverse case. Extend
the `chord.rs` row in `primitives.md` to name both users.

## Nits

### 3. Agent terminal launch is built in three places

`kira-core/src/view/agent_start.rs:64` is the shared `open_agent_terminal`.
`kira-ade/src/plan/flow.rs:466` is a second function with the same name and body, with 80 by 24 as
literals. `kira-shell/src/restore/mod.rs:186-195` builds the same `Launch` by hand.
A field added to one is missed in the others.

Fix: split the launch builder out of `open_agent_terminal`, use it in `restore`, delete the copy in
`flow.rs`.

### 4. Operations panel keeps a focus handle for every row it ever drew

`kira-shell/src/operations/mod.rs:71`, `kira-ui/src/list/virtual_list.rs:160`. `row_focus` inserts
one `FocusHandle` per key and nothing in `kira-ui/src/list` removes one. Log entries are evicted, their
handles are not, so the map grows for the window's life. Small per entry, unbounded over a long
session.

Fix: `ListHandle::retain_rows(keys)`, called from `OpsPanel::arrange`.

### 5. A pull that worked can show as failed

`kira-shell/src/settings/config_sync.rs:63-68`. After apply succeeds and "pulled" is announced, a
failing status call becomes the pull's error. Vue (`ConfigSyncPane.vue`, `pull`) ends at apply.
Scenario: status call fails once after a good apply; user hears "pulled" and sees an error.

Fix: do not return the status error from `pull`; leave the refresh to the shared `ConfigSync`.

### 6. Row grip repeats the resize key arithmetic

`kira-shell/src/approvals/kinds.rs:2727` `size_after_key` matches arrow, Home and End by name for the
row grip. `kira-ui/src/panel/grip.rs` already owns those keys as `GripKey` for `resize_grip`.

Fix: give `resize_grip` a vertical axis and use it for the row grip.

### 7. End of a reveal's grace also drops a newer reveal of the same key

`kira-core/src/view/reveal.rs:336` calls `forget`, which clears `pending` as well as `held`.
Scenario: a key is revealed again just before its grace ends and the gate question is still open. The
timer removes the new ticket and the answer is dropped with no message. Narrow: a held value is
normally toggled, not revealed again.

Fix: expiry removes only `held`.

## Checked, nothing found

Settings writes stay ordered and one refusal does not drop later ones. Revealed values stay out of
query caches and are dropped after the grace. Notification and usage polls stop on hidden windows.
Theme setters return early when unchanged. Op-log page sizes match Vue.
