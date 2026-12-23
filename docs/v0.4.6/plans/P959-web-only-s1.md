# P959 step 2: web-only fates, stream 1

All `@web`. Files are `ade-v2-*.spec.ts`.

| File | Test | Reason |
|---|---|---|
| last-said-layout | the Main tab box is two lines… | line clamp and `line-height` are CSS layout |
| last-said-layout | the plan card clamps at two lines… | same |
| notes | short notes show in full…; entries sit close | DOM overflow and spacing probes |
| plan | weekend bands carry the hatched pattern | `background-image` gradient |
| plan | a card shows its step, progress, span and a one-line title… | `text-overflow`, `white-space` |
| plan | a card is a 6px rounded box… | radius, border widths, root colour variable |
| plan | the task open in the panel is marked… | border widths, `outline-style` |
| plan | pressing a card shows no ring… | `:focus-visible`, `box-shadow`, `ring-*` class |
| plan | plan cards use colour only for the edge… | Tailwind colour classes |
| plan | branch tooltip shows plan colours | tooltip colour probes |
| plan | each day has a left bar… | bar radius and geometry |
| plan | the timeline has no date gutter… | scan of every DOM node's box |
| pr-glyph | the pending dot pulses… | CSS animation, `prefers-reduced-motion` |
| proof-chain | the markdown step draws at full height | rendered SVG size, `overflow` |
| proof-chain | summary and step text select | browser text selection |
| retention | leaving ADE collects the shell… | CDP DOM node counts |
| shell-bar | at 1440px the top bar is one grid line | CSS grid, root variable height |
| task-panel | Main tab rows share one grid | `min-height` |
| task-row | a task card has a 1px edge in its colour… | border widths, `--band` variable, `outline-style` |
| task-row | plan rows keep fixed columns… | `keyGeometry` helper is web only, `text-overflow` |
| task-step | a long step is cut to 20 characters… | `max-w-[20ch]` class |
| task-title-line | a long task title stays inside the colour band… | sets `--kira-font-size` on the root |
