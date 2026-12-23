# P959 stream 3: requests

Paths under `apps/kira-space/tests/ui/`. Each listed spec keeps its old code, so it still fails N28 or the strict typecheck until
the request lands.

## Parts (`driver/parts.ts`)

- `graph-node` (web `circle`, mark `graph-node`), one per graph row, inside `graph-svg`: `repo-graph-badges`, `repo-graph-columns` (row node on its subject line: compare box centres, not `cy`).
- `graph-edge` (web `path`, mark `graph-edge`): `repo-graph-branch-order` (lane counts).
- `graph-edge-dashed` (web `path[stroke-dasharray]`, mark `graph-edge`, attr `[data-dashed="true"]`): `repo-graph-branch-order` (`toHaveCount(0)`).
- `diff-original` (web `.editor.original`, mark `diff-original`): `repo-workspace` (next to `diff-modified`).
- `repo-head` (web `.repo-head`, mark `repo-head`), `worktree-badge` (web `.worktree-badge`, mark `worktree-badge`): `repo-workspace`.
- `multi-diff-path-dir` (web `.path-dir`, mark `multi-diff-path-dir`): `repo-workspace`.

## Support helpers, neutral

- `pageWindowKey(page)` in `support/gitStreamMock.ts`: `inMockPage(page, () => new URLSearchParams(location.search).get('window') ?? 'main')` (the GPUI realm has no `location.search`, so `?.` or `?? ''` there). Used by `git-bound`, `git-bound-writes`, `git-bound-review`, `git-graph-plane`.

## Support helpers, web by nature (`webPage`/`webLocator`; callers are tagged `@web` where the fates file says so)

Move the named browser code out of the spec, behaviour unchanged.

- `repo-floating-geometry`: append the fixed `data-kira-tip` button to a container (line 21).
- `repo-file-tree`: dispatch a lone `dblclick` on a locator (line 28).
- `repo-graph-change-request-index`: dispatch window `blur` then `focus` (lines 144, 145). Or a driver window-focus event, then untag.
- `repo-graph-columns`: widest date text width in the cell's font (line 66); set and count `data-rebuild-marker` on header cells (lines 251, 257); per-row node and subject y (line 101, neutral once `graph-node` exists).
- `repo-graph-badges`: row node `cy` (line 61, neutral once `graph-node` exists).
- `repo-graph-branch-order`: `d` of each path in a row (line 142; with `cx` of the first circle, line 136).
- `repo-graph-keep-state`: tag a node with `data-p342` / `data-p343` (lines 77, 270).
- `repo-graph-lines`: `laneLineCoverage` (screenshot and pixel read).
- `repo-graph-paging`: `scrollToRow` and `visibleReports`.
- `repo-graph-stream-lanes`: install the laneless-row `MutationObserver`, read its counts, and `expectAllRenderedRowsHaveLanes`.

## Driver

- `toHaveAttribute('label', …)` on an `optgroup` (role `group`, hidden while the select is closed): `repo-script-picker`. Playwright gives it no accessible name, so the spec reads the attribute.
- `selectOption` on a `NativeSelect` mark: `repo-commit-detail`, `repo-script-picker`, `repo-services`.
- `aria-valuenow`, `aria-valuemin`, `aria-valuemax` as mark attributes: `repo-resize`.

## Tools

- `compare.ts` reports a test that gained ` @web` as gone plus new. It should ignore the tag in titles.
