# Mid-chapter review: kira-ui

Base `e7c1453fb3`, tip `8b327c9d12`. Area `apps/kira-space-gpui/crates/kira-ui`. Paths below are
relative to its `src/`. Read from diff and source; nothing built or run. `gallery/` pages and the
constants of `scale.rs` got no line-by-line read.

Counts: 1 important, 5 nits.

## Important

### 1. `clipped_tip` never arms its tooltip in an idle window

`controls/quiet.rs:237`. `on_children_prepainted` stores `cut` without a notify, then calls
`window.refresh()`. GPUI 0.3.0 `Window::refresh` does nothing unless `invalidator.not_drawing()`
(`window.rs:3031`), and prepaint runs in `DrawPhase::Prepaint`. So no new frame is asked for.

Scenario: review sync fails, `kira-review-window/src/review/mod.rs:61` draws the cut error. That
frame draws with `shown == false`. Nothing else redraws, reader hovers the text, no tooltip opens.
It works only once something unrelated redraws the view. A resize that cuts or uncuts the text lags
one frame the same way.

Fix: notify from the state update, `cut.update(cx, |cut, cx| { *cut = now; cx.notify(); })`, and drop
the refresh. `use_keyed_state` already observes the state for the current view. `scroll.rs` solves the
same case with `cx.defer` and `cx.notify(view)`. Same defect sits in `controls/clamped.rs:77`, older
than this diff: "Show more" and the clamp wait for an unrelated redraw. Fix both together, best
through one shared helper, as both measure children and store a flag.

## Nits

### 2. `row_error` and `value_button` draw several lines for a multi-line value

`controls/row_error.rs:74`, `controls/press.rs:73`. Both use `.truncate()` over raw `text(..)`. A
truncated box still breaks at `\n` (`primitives.md`, "One-line text"). `clipped` in the same module
and `error_chip` handle it.

Scenario: a driver returns a connect failure with a line break; `kira-connect/src/row.rs:285` passes
`status_detail` unchanged into a fixed-height tree row, and the second line spills over the next row.
Same for a variable holding a PEM key in `kira-api/src/request/popover.rs:610`.

Fix: build both from `clipped(..)`, or run `single_line` on the text first.

### 3. `popover_footer` copies `ToolbarKind::Footer`

`overlay/popover.rs:28`, `panel/toolbar.rs:125`. Same flex row, end alignment, `S_2` gap, `S_3` and
`S_2` padding, top hairline. One screen uses `popover_footer` (`kira-connect/src/panel.rs:408`), two
use the toolbar kind (`kira-shell/src/host_indicator.rs:85`, `running_ops.rs:224`).
`primitives.md` lists each as the footer to use.

Fix: keep one. Move the connect panel to `toolbar().kind(ToolbarKind::Footer)`, delete
`popover_footer`, its gallery entry and its table row.

### 4. Concealed textarea hides its caret and selection

`forms/input.rs:724` (`covered`). The dots sit on an opaque `BG_INPUT` sheet drawn after the editor,
so caret and selection are painted under it. The sheet also has no scroll offset: text longer than
the box scrolls beneath while the dots stay put.

Scenario: in the connection paste panel with text hidden (`kira-connect/src/paste_panel.rs:215`),
reader clicks into the pasted text to fix it and sees no caret. The web uses
`-webkit-text-security`, which keeps both.

Fix: draw the caret above the cover from the editor's own caret bounds and offset the sheet by its
scroll. If that is not worth it, state the limit in `known-open-items.md`.

### 5. `Roving::on_move` promises a call that type-ahead never makes

`list/keys.rs:374` says arrows, Home, End and type-ahead moved the stop. `type_ahead`
(`list/keys.rs:284`) moves the focus and never runs `calls.moved`. No current caller of `on_move` was
found broken: `kira-data/src/proof/step.rs:510` has no row labels, so type-ahead is inert there. The
next labelled list with a detail pane keeps showing the old row.

Fix: run `calls.moved` after a type-ahead hit, or drop type-ahead from the comment.

### 6. `content` lost its doc comment to `small_text`

`controls/button.rs:385`. The line "What the button draws after its icon and label. The caller names
the button then." now opens the comment of `small_text`, and `content` has none. The naming rule it
states is lost where it applies.

Fix: move that line back above `content`.
