gpui-component 1.1.0 (Apache-2.0, `LICENSE-APACHE`), unchanged but for twenty-two changes.

`src/input/popovers`: `set_popover_decorator` lets the app wrap the completion menu, its rows and the
hover and diagnostic text, which the crate draws itself, so UI specs can mark them.
`set_completion_look` gives the completion menu a set width, its row height and a glyph per row, as
Monaco's suggest widget has, styles the matched characters, and sets the caret's popups against
their line.

`src/table/state.rs`:
the row context menu builder holds a `WeakEntity` of the table, not an `Entity`. Upstream's `row_menu`
keeps the builder, so the table owned itself and never dropped. Drop this copy and the `[patch.crates-io]`
entry in `Cargo.toml` when a gpui-component release fixes it.

`src/diff/mod.rs`: `Diff::line_suffix` draws app content after one line's text (inline blame), and a
line with `on_line_click` takes the click across its whole row, not only over its text.

`src/diff/mod.rs`: `Diff::on_box_layout` reports the bounds of each drawn line, line number and fold, so
the app can lay its spec marks over rows the crate draws itself.

`src/diff/state.rs`: `DiffState::step_to_line` brings a shown line into view for keyboard caret moves
and refuses a folded one; upstream's `scroll_to_line` unfolds and jumps the line to the top.

`src/input/gutter_style.rs`: `GutterStyle::with_min_number_width` keeps the line number column as wide as
Monaco's five characters.

`src/input/editor.rs` and `input.rs`: `Editor::active_line(false)` leaves the caret's line unfilled, as the
web's editors do.

`src/diff/mod.rs`: a diff row is 1.5 times the font size, as the editor's and Monaco's rows are.

`src/root.rs`: a rem is 16 px, as in a browser, not the theme's `font_size`, which now sizes only
the root's text. Upstream ties both to `font_size`, so a 12 px app drew every rem length (spacing,
control heights) at three quarters of its web twin.

`src/diff`: the hooks a review layer draws with. `Diff::line_number_content` replaces one gutter number
with app content, `Diff::rows_above` adds app rows before source lines (`DiffBoxKind::RowAbove`),
`DiffAnnotation::bare` drops the card's frame, `Diff::on_line_hover_change` names the line left as well
as the one entered, and `DiffState::unfold_line` and `selected_source_lines` unfold one line and read
the selection. `DiffBoxKind::Line` says whether characters in it are painted as changed, and which source byte
ranges are painted in a colour of their own.

`src/diff/mod.rs`: `Diff::line_edge` paints a bar at the leading edge of a line's gutter, taking no
room, for the reviewed rail.

`src/diff/presentation.rs`: a syntax span is 8 bytes (`u32` start, `u16` length, `u16` index into one
table of names and application styles) and the flattened span list is sized once. A 5 MB diff holds
about 1.9 million spans, at 120 bytes each upstream. Lines over 65,535 bytes get no syntax spans,
whatever limit the app sets.

`src/diff/document.rs`: a source line is 24 bytes, its number and offsets into its side's source. `Line` cuts
its text and expands its tabs when read; only a line over one 512 byte run keeps them. Upstream holds
168 bytes and the strings for every line. `DiffFile::source_lines` hands out `&str`.

`src/diff/mod.rs`: `Diff::look` takes a `DiffLook` and draws as a code editor does: fixed line number
columns (with room before the original one in a split diff), a narrow sign lane, no row padding, the
changed line and word fills from the app over the code only, and a slash hatch where one side lacks a
line. Without it the drawing is upstream's. `DiffInlineUnit::Character` emphasizes runs on paired lines however little they share, and joins
runs no more than 2 unchanged characters apart.

`src/highlighter`: `input_highlighter_factory` is public, so `kira-editor` lays SQL and bracket colours over the
library's own highlighter.

`src/diff/mod.rs`: a span highlight with a transparent fill keeps the fill under it, so a text colour alone does
not erase a changed word's fill.

`src/diff/mod.rs`: `Diff::line_span_highlights` asks the app for one line's span highlights as it draws
the line. `span_highlights` takes the whole set and indexes it on every draw.

`src/diff/state.rs`: `DiffState::is_presented` says whether highlighting is in, so the app can release
the heap that work freed.

`src/highlighter`: `after_tree_drops` runs a closure behind the syntax trees queued for the drop
thread. A release before they are gone left about 160 MB of a 5 MB diff's trees in the heap.

`locales/ui.yml`: a diff fold reads "N hidden lines" in English, as Monaco's.

`src/diff/mod.rs`: `DiffLook::overview` draws Monaco's change ruler beside the rows.

`src/diff/mod.rs`: with soft wrap, a split row's shorter side is hatched down to the other's height, and the ruler
places rows by proportion once the list scrolls.

`src/diff/mod.rs`: a split diff with `DiffLook` folds each side in a row of its own, its control in the gutter, and
hatches the side opposite a card.

`src/input/input.rs`: a code editor pads its far side as little as its gutter side (6 px at most, not the size's
10 px). The engine keeps its own margin there, so text wrapped a word before Monaco's did.
