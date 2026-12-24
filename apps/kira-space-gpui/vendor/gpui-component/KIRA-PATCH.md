gpui-component 1.1.0 (Apache-2.0, `LICENSE-APACHE`), unchanged but for three changes.

`src/input/popovers`: `set_popover_decorator` lets the app wrap the completion menu, its rows and the
hover and diagnostic text, which the crate draws itself, so UI specs can mark them.

`src/table/state.rs`:
the row context menu builder holds a `WeakEntity` of the table, not an `Entity`. Upstream's `row_menu`
keeps the builder, so the table owned itself and never dropped. Drop this copy and the `[patch.crates-io]`
entry in `Cargo.toml` when a gpui-component release fixes it.

`src/diff/mod.rs`: `Diff::line_suffix` draws app content after one line's text (inline blame), and a
line with `on_line_click` takes the click across its whole row, not only over its text.
