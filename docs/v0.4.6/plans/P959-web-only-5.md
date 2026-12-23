# P959 step 2, stream 5: web-only fates

## Tagged `@web`

| Spec (`studio/`) | Tests | Why only a browser can run it |
|---|---|---|
| `budgets.spec.ts` | interaction budgets | Wall-clock frame timing and mutation observers |
| `perf.spec.ts` | perf tripwires | Frame timing from `requestAnimationFrame`, DOM cell count, app globals |
| `slick-grid-layers.spec.ts` | both | CDP layer tree and restyle trace |
| `slick-grid.spec.ts` | spike exit criteria; teardown with a catch-up render; listener net | Style tags, retention globals, mutation counts, patched `addEventListener` |
| `slick-grid.spec.ts` | catch-up pacing; runway onset; pacing with insert rows | Scroll trace global and frame pacing |
| `slick-grid.spec.ts` | scroll event after teardown | Dispatches DOM scroll events |
| `slick-grid.spec.ts` | both 150ms select-all gates | Wall-clock time of a synchronous DOM click |
| `slick-grid.spec.ts` | gutter and header move in the same task; fast vertical scroll | Reads layout in the same task or frame as a scroll write |
| `slick-grid.spec.ts` | column min-width and overscroll | `overscroll-behavior` is a CSS scroll property |
| `slick-grid.spec.ts` | column-resize drag keeps the grid | Claims DOM node identity through a stamped attribute |
| `tooltips.spec.ts` | flips below; shifts back on-screen | Injects a DOM trigger and dispatches a pointer event |

## Listed by the codemod, kept neutral

- `console-script.spec.ts` DELIMITER script: neutral once `pasteText` lands.
- `data-view.spec.ts` pagination test: neutral once `themeColor` and the search-match parts land.
