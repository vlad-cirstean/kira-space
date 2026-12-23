gpui-component 1.1.0 (Apache-2.0, `LICENSE-APACHE`), unchanged but for one hunk in `src/table/state.rs`:
the row context menu builder holds a `WeakEntity` of the table, not an `Entity`. Upstream's `row_menu`
keeps the builder, so the table owned itself and never dropped. Drop this copy and the `[patch.crates-io]`
entry in `Cargo.toml` when a gpui-component release fixes it.
