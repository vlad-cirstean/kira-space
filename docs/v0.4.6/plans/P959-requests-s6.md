# P959 stream 6 requests

Spec lines below keep their web form until a request lands. Paths are under `apps/kira-space/tests/ui/studio/`.

## Test ids, parts, attributes

- `CodiconIcon`: `data-icon="<name>"`; replaces `.codicon-*` and `.codicon` in approvals-exec{,-cli,-layout,-order}, consistency-docker-automations, tab-window-move, tree.
- `ModeSwitcher` button: `data-active`; replaces `toHaveClass(/is-active/)` (mcp-prepare, mode-switch, tab-multi-select, tab-window-move) and `aria-pressed`.
- `TabStrip` chip: `data-dragging`; replaces `.opacity-50` and `toHaveClass(/opacity-50/)` (tabs, tab-multi-select). Script group entry: same (script-order).
- `ToggleGroupItem`: `data-active`; replaces `data-state` (definition, mode-switch, mutations, tabs).
- Filter rows of the tree filters dialog: `data-check="on|off|partial"`; replaces `data-state` (tree).
- Tree filters dialog: test ids for `.cached-note` and `.object-checkbox-label` (tree).
- Grid cell and row: state attribute for `pending-edit` and `pending-delete` (mutations).
- Toolbar count button: `data-stale` (leaks). Studio settings nav entry: `data-depth` (studio-mcp-settings).
- Approval fields: mark for `.sr-only` (approvals-exec-layout); mount path token and action icon carry `data-tone` or `data-syntax` (approvals-exec-cli, approvals-exec `toHaveClass`).
- `UserInputsPanel` label: test id `api-input-label-<name>` (approvals-sections `label`).
- Autocomplete prefix label: test id and `data-active` (autocomplete `.p-input span`, `text-state-on`).
- Monaco: part for the focused suggest row (`toHaveClass(/focused/)`), for `.main`, and for a syntax token span (definition).
- Parts `tree-label` (`.label`), `tab-title` (`.tab-title`), `workbench-shell` (font-roles, workbench).
- Highlight `<mark>`: part `text-mark` (e2e-db-params, ui-leftovers-docker-automations).

## Web-by-nature helpers (`testing/ui/webOnly.ts`)

- `rejectClipboardWrites(page)` (autocomplete, Copy document rejected).
- `strayLucideIcons(panel)` (consistency-docker-automations).
- `appRetention(page)`: `__kiraRetainedBytes`, `__kiraRetention`, `__kiraTreeConnectionIds` (leaks).
- `scrollTrace(page)`: start, stop and the traced scroll (scroll-trace).
- `inkBounds(locator)`: screenshot and canvas read (mode-switch).
- `rowStripe(row)`: `::before` content and left border; no value without a browser (tree, inside a test that otherwise runs on GPUI).
- `scrollbarCornerColour(page)` (workbench).
- `inlineStyle(locator)` or the helper choice for `span` with `style` colour (ui-leftovers-docker-automations, two `@web` tests).

## Attributes no mark has

The driver throws on these; decide: add to `isMarkAttribute`, or give a `data-*` value.

- `aria-pressed` (kept-variables-user, mode-switch, panel-find, workbench), `aria-level` (tree), `aria-invalid` (approvals-exec-input).
- `placeholder` (approvals-exec-cli), `type` (approvals-exec-input, e2e-user-value), `tabindex` (list-keyboard-docker, tree).

## Atomic list reads

- `UiLocator.allAttributes(name)`: `studio/support/attributes.ts` `attributeOfEach` reads element by element, so an element that leaves mid-read gives null and the poll reads again. A driver method would replace it.
