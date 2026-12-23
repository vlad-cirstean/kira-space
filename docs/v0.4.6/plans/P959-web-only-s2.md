# P959 step 2, stream 2: web-only fates

`@web` is set with the Playwright `tag` option, so test titles do not change.

| Test (`apps/kira-space/tests/ui/`) | Reason |
|---|---|
| `agent-usage`: the readout uses the interface font like the rest of the bar | Claim is a computed font family |
| `approvals-alignment`: every Studio kind lines up; task requests line up | Text baseline probe inserts DOM nodes; font variant and Monaco layer styles |
| `approvals-payload`: the two Monaco load tests | `MonacoEnvironment` global of the web editor |
| `automations-mcp`: an agent run's log text selects | CSS `user-select` and native drag selection |
| `capture`: title focused and selected on open; pushed item refocuses | DOM input selection range and `blur` |
| `consistency`: reduced motion | CSS animation duration under `prefers-reduced-motion` |
| `copy-icon-button`: a rejected clipboard write | Replaces `navigator.clipboard.writeText` |
| `docker-logs-copy`: live follow keeps the newest 20000 lines | DOM range selection and `DataTransfer` |
| `focus-ring`: rings never animate | Web Animations API |
| `network-offline`: a raw mutation runs after the window goes offline | Browser `offline` event |
| `operations`: Copy details and Copy error; hovering a row shows Copy command | Claim is the history of clipboard writes |
| `panel-resize`: a release the splitter never sees | DOM event suppression |
| `resize-handle-color`: line handle, Monaco sash, SlickGrid column handle | `box-shadow`, CSS variable, `::after` |
| `selection-colour`: text selection grey; keyboard-focused switch ring | `::selection`, `outline-*` |
| `shortcut-hints`: the whole Linux UA group | Overrides `navigator.userAgent` |
| `shortcut-hints`: the two right-aligned chord tests | CSS `padding-right` of the menu item |
| `terminal-links`: resizes that keep the grid | Injects CSS on the terminal host |
| `terminal-paste`: native paste with ESC | Synthetic `ClipboardEvent` with `DataTransfer` |
| `ui-leftovers`: default cursor; KeyValue right-click; tooltip above TextPromptDialog | CSS `cursor`, `MutationObserver`, `z-index` |
| `window-chrome`: title right after window controls; metrics sample tooltip | CSS custom property and padding; token colour probe |

Not tagged, expected on the pending list until the view or a request gives a neutral form: `agent-usage` colour and
font-weight tests (text runs carry colour), `graph-blank-rows`, `terminal-file-links`, `prompts-typing` (typing in an
injected field), `ui-leftovers-git` utility-class assertions, `ui-leftovers` `bg-search-match` and `text-subtle`,
`color-rails` `swatch-none`, and single CSS lines in `operations`, `operations-db`, `automations-module` and
`selection-colour`.
