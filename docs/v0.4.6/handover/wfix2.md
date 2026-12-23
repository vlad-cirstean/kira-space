# wfix2: GPUI side of the widget specs

State: `apps/kira-space/tests/ui/widgets` is 94/94 on web, 91/94 on GPUI.

## Done

controls, dialogs, lists, log, menus, pickers, tabs, tooltips-and-toasts, tree: green on GPUI.
forms 13/15 and splits 5/6.

- Marks carry `placeholder`, `aria-invalid`, `checked` (true/false/mixed); `Role::Image`, `RadioButton`, `Splitter` map to `img`, `radio`, `separator`.
- Overlay page opens dialogs, confirms, prompt, context menu and menu from buttons, tooltips from hover on `gallery-tooltip-*`, as the web twin does. A modal hides the tooltip row, as web `aria-hidden` does.
- Menu: Escape closes every level, Left closes one. Press on the menu no longer reaches the context-menu backdrop (it closed the menu on mouse down, before the click).
- Dialog: focus returns to the opener on close; a destructive dialog opens on its X; focus that leaves a top dialog goes back to it.
- `Button` click focuses the button.
- Toasts page lists every toast (the capped `ToastQueue` stays the app's queue); the action closes its toast.
- Splits: one mark per pane, 1px divider takes layout space like web.

## Left

- forms: "a textarea takes multi-line text". The gpui-base editor shapes a printable-ASCII measurement string for a multi-line input. It is never painted, so the `text no mark records` guard in `kira-testhost/src/shaped.rs` reports it. Fix needs an exemption in the guard or a change in gpui-base (registry crate, not vendored). Neither done: the guard is not loosened.
- forms: "Space flips the focused checkbox". GPUI `locator.focus()` clicks, and a click toggles the checkbox, so Space toggles it back. Fix needs a host `Focus { node }` command: `protocol.rs`, `app.rs`, a kept focus handle on the record `Node`, `gpui.ts focus()`. All spec-locked.
- splits: "the divider is a focusable separator". The gpui-base resize handle has no role, focus or key seam; its renderer only paints. An overlay would take the drag from the handle (base checks the top hitbox). Fix needs a patch of gpui-base (registry crate) or a replacement handle.
