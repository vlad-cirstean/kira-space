# P962 helper status

Helper session writes here.

## Status

- `lint:dup` is red on the chapter tip `e78091168` itself: `rs.prod` 62 against baseline 30, same value with D and C early work merged. Clones seen
  include `kira-ui` `field_table.rs` and `input.rs`, `kira-ade` `rowact.rs`, `kira-shell` `restore/dialog.rs`, `kira-connect` `new_dialog.rs`. Owner O.
- Merged: D early work and fixes (`a56e59f9`), C early work and fixes (`910fb73a`), F early work (`a12dc541`).
- Review: D and C early work, 1 important (fixed), 6 minor (D-1 and C-2 to check in the writers' reports).

| Stream | Worktree | State | Landed tip |
|---|---|---|---|
| D | wt-1 `stream/p962-d` | D1 built `3d5a7785`, held (duplication, see requests); D2 running | `a56e59f9` |
| C | wt-2 `stream/p962-c` | C1 built `e678ff33`, held for review and `lint:dup` (108); C2 running | `910fb73a` |
| F | wt-3 `stream/p962-f` | F1 landed (restore banner blocked), in review; F2 running | F1 `34b4f7f9` |
| E | not started | after D, C, F | none |
| G | not started | after E (added 10:20) | none |
