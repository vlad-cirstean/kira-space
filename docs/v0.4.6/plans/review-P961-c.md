# P961 review packets, stream C

## C-1 and C-2 (High tier)

Base `089759d77`, tip `12b684505`, branch `stream/p961-c` (landed on the chapter as it went).

C1: terminal crate, tab kinds and buffers, terminal tabs. Left: `PreparedScriptBar` (no wave 2
source), tail and paste helpers. Terminal specs stay pending until the repo panel (D) lands.

C2: window chrome, status bar update and resource items, notifications, window boot. Left: agent
usage and agent status items, `SHOW_BACKGROUND_KEY`, secret-storage accessors, W9, W10. Four
`update-dialog` specs wait on F's routed prompt `Kind::UPDATE`; three `window-chrome` specs wait on
a date format and on the project and operations panels.

C3: tab multi-select, tear-off, move between windows, terminal screen hand-over
(`kira-terminal/serialize.rs`, `kira-core/tabs/window_move.rs`). Pending: tab-switch retention
(console, browse, gRPC views), move and set specs needing the Automations new-tab slot, the API
screens, the script-run view or the opened-files window; the `tabs` spec that reads `data-state`.

Web lines: `TabStrip.vue` states `data-dragging`; `encodeFrame.ts` skips a null offset.

## O packets (owner requests)

Harness (`kira-testhost`, spec-locked, each with a lock row): key press sends modifiers, pending
timers run and focus drops before close, the window is activated, wrap measuring strings are not
reported, Cmd+A selects all. `kira-ui` marks: `scroll_at`, `text_input`, image, role. Widget and
core seams: menu shortcut mark, `data-tab-kind`, tab strip wrapper marks, dialog body mark,
`named_colour_chip`, `set_message_defaults`, `open_menu`.

Open for C: `Combobox` `text-mark` part marks (no crate states them yet), the graph icon text
colour, the diagnostic popover decorator in vendored `gpui-component`, dialog Tab loop, submenu
flip, picker popover focus, formatter caches and the other after-0b owner items.
