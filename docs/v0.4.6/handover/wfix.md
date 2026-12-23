# wfix handover

Branch `stream/p960-wfix`, base 2251cc201. The four widget spec files pass on GPUI (34/34) and web (34/34).

## Done

- Log: opens at the top, as web. `FollowTail` is unchanged; `log_lines` skips the first scroll-to-bottom and re-reads after
  the first layout (`FollowTail::unseen`). Item 0 was measured by `uniform_list` but never painted while following, which
  was the `text no mark records: "line 0"` failure.
- Combobox: option mark `<id>-option-<value>` (still `data-value`), `data-highlighted=""` on the active row only,
  no row highlighted until Down or typing (web), Enter does nothing with none, failed list `<id>-failed`, custom error
  `<id>-error`, disabled options carry the disabled state, a `Current` badge (`Combobox::current_label`), the search
  input takes focus when the combobox is first drawn.
- Tab strip: marks `tab` (`data-tab-id`, `data-active`, `data-preview`, `data-pinned`), `tab-strip-pinned`, `tab-strip-row`
  (carries the scroll handle), `tab-title`, `tab-badge`, `tab-close`. The strip has a focus handle; Left and Right step the
  active tab (`step_tab`) through `on_activate`. The row scrolls to the active tab only when the active tab changes, so a
  wheel is no longer undone. `tab-dirty` stays (web has no equivalent mark).
- Tab list (`tabs`): items are role button with toggled state (`aria-pressed` on the driver), disabled state set.
- Driver: `selectors.ts` reads a toggled button as `aria-pressed` (checkbox, switch, radio stay `aria-checked`).
  `Mark::highlighted`. Both locked files, own lock-row commit.
- Gallery pages: `panels` keeps the strip tabs and the tab list selection in state (click activates, close removes),
  columns 460 wide with the log sections before the split panes so the specs' targets sit inside the 1440x960 window,
  strings "No output yet." and "Earlier output dropped". Dirty tab moved to the overflow strip (web data has none).

## Signature changes (callers outside this tree)

- `kira_ui::overlay::palette(query: &PaletteQuery, items, empty)`; was `&Entity<InputState>`. New
  `PaletteQuery::new(placeholder, window, cx)`, `.text(cx) -> SharedString`, `.clear(window, cx)`, re-exported from
  `kira_ui::overlay`. kira-core builds the palette host on this and never names `InputState`.
- `TabStrip::on_context_menu(Fn(&str, Point<Pixels>, &mut Window, &mut App))`: tab id and pointer position. kira-core wires
  `tab_menu` to it.
- Strip marks are `tab`, `tab-strip-pinned`, `tab-strip-row`, no longer `<id>-tab` and `<id>-pinned`; combobox rows are
  `<id>-option-<value>`.
- `Combobox::current_label(text)`, default `Current`.

## Hue tokens

`olive`, `cyan`, `indigo` need no token: the web maps them to `lime`, `sky`, `blue` (`packages/theme/src/colour.ts`
`LEGACY`). The join maps the names in `kira-core` `rail_colour`.

## Skipped

- Web `VirtualList` has no disabled rows and no type-ahead; GPUI keeps both. The list spec avoids row 2.
- Gallery strings read from `gallery.json`: the Rust pages still hardcode their rows, aligned by hand.
- Shift+F10 / menu key opening a focused tab's menu is not bound.
- Combobox focuses its input when first drawn, not on each popover open: `picker_popover` keeps the state keyed, so a
  popover that stays mounted between opens would not refocus.
