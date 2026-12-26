# Review of changes since the mid-chapter review

Base `8b327c9d12` (the tip every mid-chapter reviewer pinned). Tip `09858c8f91`. 443 files, +11,730 -5,611.
Read only: no code changed, no build, lint or test run. Findings come from source, none was reproduced.
Commits after the tip are not covered; duplication and porting fixes were still landing.

Counts: 0 high, 1 medium, 3 low.

Paths: `x/y.rs` means `apps/kira-space-gpui/crates/kira-x/src/y.rs`.

## Coverage

- Read: diffs of all GPUI crates, the vendored `gpui-component` change, packaging scripts and workflows, wire
  generator, stream write gate, fixture commands, UI driver helpers.
- Read in part: `docs/PACKAGING.md`, `docs/architecture/primitives.md`, `scripts/checks/gpuiBlocks.ts` (first half).
- Skimmed or not read: spec files, locale catalogs, generated wire code. No spec was checked for lost assertions.
- Left out on request: MCP table restrictions, data masking.
- Taken as decided, not reported: Dock Quit and logout drop unsaved edits without asking, `cargo-packager`,
  spec lock without its separate-commit rule.
- `review-duplication.md` owns 29 duplication findings. None is repeated here.

## Functional correctness

### F1 (Medium) macOS stores a wrong place for a window that jumps to another display

`app/window.rs:217-223`, reported from `app/window.rs:584`.

`bounds` adds the origin of `window.display(cx)` to `window.bounds()`. The two disagree during a display change:

- `window.bounds()` is relative to the native window's current screen (`gpui_platform_macos` `window.rs:964`).
- `window.display()` reads a cached id (`gpui` `window.rs:3803`). Only `display_changed` updates it, in a task
  queued after `windowDidChangeScreen` (`gpui_platform_macos` `window.rs:3517`).
- `windowDidChangeScreen` first runs the resize callback, which calls the bounds observers. They pair
  coordinates of the new screen with the origin of the old one.
- `display_changed` then tells display observers only. Nothing here observes the display, so no correction follows.

Failure: primary screen 1440 wide, second screen to its right. A window manager shortcut moves the window to
(100, 100) on the second screen. The backend stores (100, 100), not (1540, 100). Next launch opens the window on
the primary screen. A mouse drag corrects itself, as later move events use the new id.

Fix: report bounds from `observe_window_display` as well.

### F2 (Low) A submit chord can be swallowed after the previous one

`ui/overlay/chord_latch.rs:18-35`, `ReleaseWatch` at 43-53, callers `core/view/dialog_host.rs:195,218` and
`core/view/chord.rs:40`.

`spent` is app wide. It clears only on a key release or modifier change that reaches an app window.

- Focus leaves first: submit from a text field with Cmd+Enter, then Cmd+Tab away without lifting Cmd. The release
  goes to the other app. Back in Kira, the first Cmd+Enter of the next dialog does nothing.
- Cmd stays down on macOS: submit from a text field, then press Enter again for the dialog that follows. macOS
  sends no release while Cmd is down, so this second, real press is refused too.

The second press after lifting the modifier works, and the button always works.

Fix: also release when a window loses or gains activation. On macOS an action could read whether the current
key event is a repeat, which removes the second case.

## Performance and resource use

### F3 (Low) The diff change map redoes all rows on every paint

`apps/kira-space-gpui/vendor/gpui-component/src/diff/mod.rs:816-873`, turned on for every diff at
`editor/diff/mod.rs:838`.

Each paint allocates one offset per row, then walks all rows twice. It paints one quad per changed run, at least
1px tall, even when many runs shrink into the same pixel.

Failure: a diff of tens of thousands of rows with thousands of changed runs pays the full walk and thousands of
overlapping quads on every scroll frame. Cost is read from source, not measured.

Fix: keep the bars per row list, height and row height, and join bars that fall in the same pixel. The case where
content fits still reads painted lines; it has few rows.

## Architecture, maintainability, security

### F4 (Low) Two doc comments sit on the wrong item

- `core/runs.rs:200-201,233`: `OutcomeLine` and `outcome_lines` went in the middle of the comment of `run_report`.
  The enum now reads "Plain-text report to paste to an agent". `run_report` keeps only "stands in once the tab
  is gone."
- `apps/kira-space-gpui/vendor/gpui-component/src/diff/selection.rs:104-114`: `line_top` took the comment of
  `painted_width`, which has none left.

Failure: generated docs and editor hovers describe the wrong item.

Fix: move each line back to its item.

No other finding. Generated Debug output hides secret fields. The packaging entitlement is narrow and says why.

## Duplication

No finding beyond `review-duplication.md`. Checked with `primitives.md`, `families.ts` and `codegraph_explore` on
deferred highlighting, config drafts, held actions and reveals, chord latch and window bounds. Removed families
have a replacement kind in `scripts/checks/gpuiBlocks.ts`.
