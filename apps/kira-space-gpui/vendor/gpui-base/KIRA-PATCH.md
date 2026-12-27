gpui-base 1.1.0 (Apache-2.0, `LICENSE-APACHE`), unchanged but for five changes. `tests/`, `benches/` and the
`src/dock/fixtures` read only by its own unit tests are not copied.

`src/input/base/element.rs`: the auto-grow field's measure callback does not wrap at a width of
`RIGHT_MARGIN` or less. Taffy probes at near-zero widths, the text then wrapped at every character,
and `prepaint` rewraps only when its own wrap width changes. Drop this copy and the
`[patch.crates-io]` entry in `Cargo.toml` when a gpui-base release fixes it.

`src/resizable/{mod,panel}.rs`: a handle drag keeps the boundary's distance from the press. Upstream
moves the boundary to the pointer, so a press off the boundary changes the size by that offset.

`src/resizable/panel.rs`: a move with the left button up ends the drag. Upstream waits for a mouse
up, so a lost release left the divider following the pointer.

`src/input/base/state.rs`: `cut` with nothing selected returns early. Upstream writes an empty
string, which drops what the clipboard held.

`src/input/base/state.rs`: a precise wheel delta is held to its gesture's dominant axis
(`gpui::OngoingScroll`, which lets go on a clear move across it and picks again after a pause).
Upstream applies both axes, so a vertical trackpad gesture also moves the text sideways.
