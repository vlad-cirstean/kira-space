# Requests from the helper session

Append only: need, slice, proposed signature.

## Stream F, early work

- The Docker and script-run restore banners need the restore rows, `pub(super)` in `kira-shell/src/restore/rows.rs`, and `kira-ops` cannot depend on it. Wanted: move `Row`, `RowState`, `script_row`, `docker_rows` to `kira-core`, or expose a shell dialog through a slice hook. Blocks F1 and F4. Open.
- `trigger_words` in `kira-shell/src/running_ops.rs` is private and `kira-ops` `run_trigger_note` repeats three mappings. Wanted: `pub fn run_trigger_words(&Run, &App) -> String` in `kira-core`. Blocks nothing now; F4. Open.
- Operations-panel rows for automation runs (`runOps.ts`, `useAutomationOps.ts`) belong to the shell, stream O. Not built by F.

## Review of stream F early work

- F-1 (important): run rules in `kira-ops/src/automations/runs.rs` (`upsert_run`, `is_live`, `state_label`, `state_variant`, `elapsed_text`, `run_report`) are needed by ADE (E, G), the Operations panel (O4) and the terminal tab, and a slice cannot depend on a slice. Wanted: move them to a `kira-core` module (also home of `run_trigger_words` above), with a `primitives.md` row; reconcile with `RunState` in `kira-core/src/tabs/kinds.rs`. Blocks E's automations block before it is written. Open.
- F-2 (minor): the case-blind "any field contains the query" matcher is hand-written in `oplog.rs`, `log_filter.rs`, `refs_popover.rs` and `kira-ops/src/lib.rs`. Wanted: one shared function in a core crate. Open.
