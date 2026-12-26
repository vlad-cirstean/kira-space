# Mid-chapter review: kira-git, kira-git-state, kira-ops

Base `e7c1453fb3`, tip `8b327c9d12`. Diff of the three crates: 80 files, 3503 insertions, 3335
deletions. Paths below are under `apps/kira-space-gpui/crates/` unless they start at the repo root.
Read from source only: no build, lint or test ran, and no scenario was reproduced in the app.

Coverage: `kira-git` and `kira-git-state` diffs read in full. `kira-ops` read in full up to
`automations/restore.rs`; the rest (later `automations/` files, `docker/`, `repo_file/`) read as
changed lines, with full source opened where a change looked wrong. Pure styling there got a lighter
look.

Counts: 1 High, 2 Medium, 3 Low.

## 1. Architecture, structure, maintainability, security

No finding of its own. The move of hand-written pending flags and error texts to `AsyncAction`,
`held` and `answered` is sound; its one broken caller is F1. No security finding: no credential
handling changed.

## 2. Functional correctness

### F1 (High) Failed schedule-target save shows nothing

`kira-ops/src/automations/target.rs:115-129`, drawn at `:155`.

`save` runs through `self.saving`, so a failure lands in `self.saving.error()`. `render` draws
`schedule-target-error` from `self.error` alone, which only the preview read sets. Before this diff
the save wrote `self.error`.

Scenario: pick a branch, press Save, backend refuses (task archived meanwhile, script deleted). The
button stops spinning, the dialog stays open, no text appears. The schedule keeps its old target.
Web shows the save error (`packages/workbench/src/automations/schedule/ScheduleTargetDialog.vue:68`).

A stale preview error also stays up during a retry, since the save no longer clears it.

Fix: draw `self.saving.error().or(self.error.as_deref())`. Clear `self.error` in `save`, reset
`saving` in `picked`.

### F2 (Medium) Reopened graph tab leaves the backend unfocused

`kira-git/src/view.rs:417-421`, `kira-git-state/src/change_requests.rs:72`.

A new `RepoGraphView` reports focus only when it starts unwatched, on the premise "The backend starts
focused". `GitSession` outlives the graph tab, so its `ChangeRequests.focused` and the backend keep
the last value sent.

Scenario: on the graph tab, switch to another tab (sends `false`), close the graph tab, open it
again. The new view starts with `app_focused = true` and sends nothing; `focus_changed` then returns
early on equal values. The backend stays on its blurred interval and skips the pending-checks refresh
(`apps/kira-space/internal/gitsession/crsync.go:146`, `:244`, `:627`) while the graph is on screen,
until the next blur and focus. The base had the same gap; the new comment makes it a stated rule.

Fix: on construction, send the starting state whenever it differs from `requests.focused`.

### F3 (Low) Pressing the chosen GB unit switches it to MB

`kira-ops/src/docker/edit_in_place.rs:280-287`.

A single-select `toggle_group` answers an empty list for a press on the chosen item (`toggled`,
`kira-ui/src/forms/choice.rs:1015`). This handler reads empty as "not GB". Every other single-pick
handler in these crates returns early on empty.

Scenario: container Edit, memory limit shown in GB, press GB again. The unit becomes MB, and a `4`
typed next is stored as 4 MiB. Web keeps the unit: `SecondaryTabs` drops an empty selection.
Present in the base too.

Fix: return when `values.first()` is `None`. Falls away with F5.

### F4 (Low) Refs popover list can lose its tab stop

`kira-git/src/refs_popover.rs:420-424`.

`row` makes the first row the tab stop only while `self.focused` is `None`. `self.focused` clears on
a filter or tab change, not when its row disappears.

Scenario: focus a branch row, delete or rename that branch. No drawn row matches the remembered id,
every row gets `stop = false`, and Tab skips the list. Down from the filter still enters it. Web
checks that the remembered row still exists before using it
(`packages/git-ui/src/components/RefsPopover.vue:166`).

Fix: before drawing, drop `self.focused` when its id is not among the rows to draw.

## 3. Performance and resource efficiency

### F6 (Low) Review commit list rebuilds every row on each key

`kira-git/src/review_commits.rs:615`, in `commit_key`.

Each key press on a focused commit builds one `ListRow` per loaded commit, with a sha string copy
each, before `roving` looks at the key. Letters and modifiers pay as well. Cost grows with the loaded
commits: a held arrow over a review of several thousand commits allocates that many rows per repeat.
Not measured.

Fix: return early for a key `roving` does not handle, or keep the rows until the store or expansion
changes.

No other finding. Search patterns compile once per query, not per row.

## 4. Duplication

### F5 (Medium) Single-pick toggle glue has a new seam and stays copied beside it

New seam: `kira-ops/src/choice.rs:7`. The same steps (build `ToggleItem`s with no icon, weak handle,
take the first value, ignore empty, update the view) stay by hand in:

- `kira-ops/src/docker/edit_parts.rs:165` (second `choice` in the same crate)
- `kira-ops/src/docker/edit_in_place.rs:268`
- `kira-ops/src/docker/logs.rs:311`
- `kira-ops/src/automations/file_smart.rs:137`
- `kira-ops/src/automations/params.rs:256`
- `kira-git/src/repo_settings.rs:224` (a third `choice`)
- `kira-git/src/worktree_dialog.rs:415`
- `kira-git/src/search_box.rs:353`

Scenario: the "ignore empty" rule must be repeated by hand at each site; `edit_in_place.rs` missed
it, which is F3. `docs/architecture/primitives.md` has no row for the new seam, and
`scripts/dedup/families.ts` has no family for it.

Fix: move the seam to `kira-ui/src/forms/choice.rs` beside `icon_switch`, as a single-pick
constructor whose callback never sees an empty pick, with size, variant and disabled left to the
caller. Move the sites above onto it. Add the primitives row and a guard family in the same commit.
Other crates have like-named `choice` helpers (`kira-ade`, `kira-api`, `kira-connect`,
`kira-shell`); the cross-crate duplication review owns those.

Nothing else found. Copy buttons, restore dialogs, table heads, error alerts and dialog frames go
through their shared owners.
