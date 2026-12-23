# P959: GPUI gaps left by the spec conversion

Claims the neutral specs still hold that the GPUI driver, host or app cannot answer yet. A presence
claim throws or fails on GPUI. An absence claim passes when the app never emits the mark, so each
such mark also has a present claim somewhere. Web behaviour is unchanged.

## Host (`kira-testhost`)

The TypeScript side is done; each item is Rust and not done.

- `close` returns the written `storage`, so the next `open` of a context starts from it.
- Call ids stay unique for the life of the process, across contexts.
- View `probe` draws a `leak` button (driver contract teardown cases).
- Per-side border colours and widths on a mark. `border-color` with a side throws until then.
- `level` of a heading on a node, for `getByRole('heading', { level })`.

## App must render

- Every `mark` name in `driver/parts.ts`, with the attribute its row names. `grid-viewport`, `app-root`
  and `ade-row-est` are the ones without a web class.
- `graph-edge` carries `data-dashed="true|false"` on every edge.
- `codicon()`: `icon` marks with `data-icon="<name>"`; `spinning`: `data-spinning="true"`.
- `data-selected`, `data-kind`, `data-pane`, `data-diff` where a spec reads them, and `data-variant` on
  buttons.

## Marks that only an absence claim names

`side-empty`, `field-sr-label` and `native-datetime-input` have no present claim, and their count of
zero passes on GPUI whatever the app draws.

- `side-empty`: no app element has the class either, so the claim holds nothing on web. The same test
  claims the two empty-state buttons are not dialog buttons.
- `field-sr-label`: a screen-reader-only term is an HTML idiom. GPUI has no such element; the claim
  ends with the web app.
- `native-datetime-input`: the browser's `datetime-local` control. GPUI has no native control to fall
  back to; the claim ends with the web app.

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
- `domClick`, `insideAt` (GPUI has `hit`), `pasteText`, `selectedText`, `storedItem`, `windowEvent`.
  `webOnly.ts` exports them and they throw on GPUI. N28 lets an untagged test call them: a tag would
  drop the whole test from GPUI for good, and the pending list shows the gap.
- `tagName`.
- `graph-blank-rows` helpers over box geometry and `scroll`; `terminal-file-links` `textPoint` and
  editor cursor; `ui-leftovers` selection snapshot.
- Typing into an injected field (`prompts-typing`), single CSS reads in `operations`,
  `operations-db`, `automations-module`, `selection-colour`.
