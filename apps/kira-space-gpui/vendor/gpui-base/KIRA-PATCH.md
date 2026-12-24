gpui-base 1.1.0 (Apache-2.0, `LICENSE-APACHE`), unchanged but for one change. `tests/`, `benches/` and the
`src/dock/fixtures` read only by its own unit tests are not copied.

`src/input/base/element.rs`: the auto-grow field's measure callback does not wrap at a width of
`RIGHT_MARGIN` or less. Taffy probes at near-zero widths, the text then wrapped at every character,
and `prepaint` rewraps only when its own wrap width changes. Drop this copy and the
`[patch.crates-io]` entry in `Cargo.toml` when a gpui-base release fixes it.
