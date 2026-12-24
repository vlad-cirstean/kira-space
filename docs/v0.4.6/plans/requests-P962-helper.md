# Requests from the helper session

Append only: need, slice, proposed signature.

## Stream F, early work

- The Docker and script-run restore banners need the restore rows, `pub(super)` in `kira-shell/src/restore/rows.rs`, and `kira-ops` cannot depend on it. Wanted: move `Row`, `RowState`, `script_row`, `docker_rows` to `kira-core`, or expose a shell dialog through a slice hook. Blocks F1 and F4. Open.
- `trigger_words` in `kira-shell/src/running_ops.rs` is private and `kira-ops` `run_trigger_note` repeats three mappings. Wanted: `pub fn run_trigger_words(&Run, &App) -> String` in `kira-core`. Blocks nothing now; F4. Open.
- Operations-panel rows for automation runs (`runOps.ts`, `useAutomationOps.ts`) belong to the shell, stream O. Not built by F.
