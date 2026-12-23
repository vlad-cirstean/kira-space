# P959 stream 3: web-only fates

Paths under `apps/kira-space/tests/ui/`.

## Neutral, claim kept

- `repo-graph-toolbar` 'graph toolbar dividers are 1x14, centred, transparent': the injected probe became the literal transparent colour.

## `@web`, tagged

| Test | Reason |
|---|---|
| `repo-floating-geometry` 'a tooltip flips above a trigger with no room below' | injects a DOM button |
| `repo-graph-columns` 'the grid has the four columns … widest rendering' | measures text in a canvas |
| `repo-graph-columns` 'Git graph font size scales grid text and row height' | reads `font-size` |
| `repo-graph-columns` 'every cell shows a pointer cursor …' | reads `cursor` |
| `repo-graph-columns` 'a second chunk at the same lane count keeps the header columns' | marks DOM nodes to prove no rebuild |
| `repo-graph-stream-lanes` 'rows never render without their lanes …' | `MutationObserver` over added nodes |
| `repo-graph-lines`, both tests | samples screenshot pixels |
| `repo-graph-paging`, all four tests | reads SVG circle and path geometry |
| `repo-commit-meta` 'Show more reveals … the pane scrolls' | reads `overflow-y` |
| `repo-file-tree` 'the status letter is smaller than its row' | reads `font-size` |
| `repo-workspace` 'the Git panel top-level tabs render at 4px radius …' | reads `border-radius`, `letter-spacing` |
| `repo-file-tree` 'a double click event opens a pinned diff tab' | synthetic `dblclick` |
| `repo-graph-change-request-index` 'a quick blur and focus sends one sync request' | DOM window events |
| `repo-graph-branch-order` 'sibling branches that interleave …' | reads SVG path data |
| `repo-graph-keep-state`, six tests that tag a node | tag DOM nodes to prove they stay mounted |
| `repo-config-file`, `repo-config-form`, the test calling `expectHighlighted` | token colours through `webLocator` |
