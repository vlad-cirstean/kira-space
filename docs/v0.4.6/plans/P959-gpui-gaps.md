# P959: GPUI gaps left by the spec conversion

Claims the neutral specs still hold that the GPUI driver or app cannot answer yet. Each throws or
fails on GPUI, never passes. No claim was changed to get here. Web behaviour is unchanged.

## App must render

- Every `mark` name in `driver/parts.ts`, with the attribute its row names.
- `codicon()`: `icon` marks with `data-icon="<name>"`; `spinning`: `data-spinning="true"`.

## State still read from a class

`toHaveClass` throws on GPUI. Each needs a state attribute on the app element, then the spec asserts it.

| State | Proposed attribute |
|---|---|
| pending grid cell or row (`pending-edit`, `pending-delete`) | `data-pending="edit\|delete"` |
| selected or masked cell (`kira-cell-selected`, `cell-masked`), `has-indicator` | `data-selected`, `data-masked`, `data-indicator` |
| active mode tab or toggle (`is-active`) | `data-active` on `ModeSwitcher`, find toggles |
| status tone (`ok`, `err`, `warn`, `text-*`), `swatch-none` | `data-tone` |
| diff layout (`side-by-side`), focused editor or suggest row (`focused`) | `data-layout`, `data-focused` |
| solid tag icon, stale count, settings nav depth | `data-solid`, `data-stale`, `data-depth` |
| ghost tab (`opacity-50`), dragged script group | `data-dragging` |
| Tailwind utility claims (`ui-leftovers*`, `color-rails`, `ade-v2-card-icons`, `ade-v2-plan`, `ade-v2-dialogs`) | per element, or move to an `@web` test |

## Attributes no mark has

`aria-pressed`, `aria-current`, `aria-busy`, `aria-describedby`, `aria-activedescendant`,
`aria-haspopup`, `aria-invalid`, `aria-level`, `aria-posinset`, `aria-setsize`, `aria-rowcount`,
`aria-keyshortcuts`, `aria-valuenow`, `aria-valuemin`, `data-state`, `placeholder`, `type`,
`readonly`, `tabindex`, `src`, `alt`, `width`. Choose per name: a drawn-element field read by
`driver/selectors.ts`, or a `data-*` value. Filter checkboxes read `data-state` (`on`, `off`,
`partial`).

## Styles the driver cannot read

`opacity`, `display`, `border-bottom-width`, `padding-left`, `padding-top`, `row-gap`,
`text-overflow`, `line-height`, `box-shadow`, per-side border colours, text-run colour and weight
(`agent-usage`).

## Driver actions and reads

- `selectOption`, `blur`, window focus events, `timezoneId`.
- `optgroup` `label` attribute (`repo-script-picker`).
- `toHaveJSProperty('tagName', 'BUTTON')`: `ade-v2-needs-chip`, `studio/dbmcp-preview`.
- App-owned tooltip surface: `aria-describedby` and the `#id` it names (`studio/tooltips`).
- A `UiLocator.allAttributes(name)` to replace element-by-element list reads
  (`studio/support/attributes.ts`).

## Untagged tests that call a web-only helper

A named helper from `testing/ui/webOnly.ts`, or a spec helper over `webEval`, throws on GPUI, so the
test stays on the pending list. Neutral forms worth adding:

- `expectHighlighted` over GPUI text runs (`api-variables-form`, `connection-files`,
  `connection-form`).
- `selectedText`, `storedItem`, `tagName`, `pasteText`, `insideAt` (GPUI has `hit`).
- `graph-blank-rows` helpers over box geometry and `scroll`; `terminal-file-links` `textPoint` and
  editor cursor; `ui-leftovers` selection snapshot.
- Typing into an injected field (`prompts-typing`), single CSS reads in `operations`,
  `operations-db`, `automations-module`, `selection-colour`.
