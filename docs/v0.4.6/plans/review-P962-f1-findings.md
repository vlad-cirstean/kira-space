# P962 review: packet F1 (Docker module, disk, logs)

Branch `stream/p962-f`, tip `f0205e81`, base `a12dc541`. Commits `98bdf930`, `a078ed2f`, `36a06574`, `e287d7ec`, `5dc0c239`. All findings
state: open.
Files without a path are `apps/kira-space-gpui/crates/kira-ops/src/docker/`. Web files without a path are under `packages/docker-ui/src/`.

Counts: critical 0, important 9, minor 12.

Method: every F1 file read in full against its web twin and the Go side (`internal/docker`). Reuse: `primitives.md`, `families.ts`,
`codegraph_explore` (its index covers the checkout, so the tip was read with `git show`). Nothing compiled, no test run: every failure below comes
from reading.

## Destructive actions

F1 ships start, stop and restart only. No remove, no prune: neither is in the diff. Read in full, no finding of their own:
ids are captured per row, menu or button; one busy guard per id; "Stop all" and the group stop take running members only; no confirm, as on web.
F1-4 is the one case where a Stop button outlives its container.

## Important

- **F1-1** `common.rs:476-480`, `panel.rs:320-331`. Left and Right run `on_select`. `RowFocus` counts only up, down, home and end as a move, but
  `on_toggle` turns tree keys on and `VirtualList` calls `on_select` after a Left or Right move too. Left on a grouped container moves to its group
  and collapses it. Right on an open group opens the first container. Web only moves the focus. The spec presses Left and Right on the group row
  only, so it misses both. Fix: use `VirtualList::on_move` (`61fe2e21`, on the chapter branch, not at this tip) and drop the `moved` watcher; it is
  a parallel of that seam.
- **F1-2** `store.rs:571-585`. Stats stay dead after a context switch to the same engine. Go `useContext` calls `stats.reset()`, which drops
  every window. GPUI subscribes again only when the running ids change. Pick `default` while Automatic already uses it: CPU and memory freeze in
  every window until a container starts or stops. Same after an engine restart that brings back the same running ids: `sync` returns early while
  the engine is down and keeps `subscribed`. Web subscribes again on each new container list. Fix: clear `subscribed` when the status is not ok
  and on each context switch, seen from any window.
- **F1-3** `store.rs:163-167`. Stats of other windows are taken in. Go emits per window (`EmitTo`), `hub::subscribe` delivers all of them, and the
  handler never reads `push.window`. Two windows in Docker mode: each gets both feeds, so the 60-sample history covers half the time and every
  point is doubled. Fix: take a push only when its window is `window_key`.
- **F1-4** `detail.rs:712-731`. A removed container keeps its detail. Old data wins over the read error. Run `docker rm -f` on the open
  container: the pane still says running, with a live Stop button that then fails. Web shows the error state. Fix: check the error first.
- **F1-5** `store.rs:613`, `panel.rs:240-255,389,490-537`, `overview.rs:369-385`. A loading or failed read shows as empty. `data()` maps both
  to an empty slice. Containers call fails while the status is ok: "No containers", no error, no Retry. The same text flashes on each first load.
  Web `QueryState` has loading, error with Retry, and empty. Fix: give the lists the query state.
- **F1-6** `logs.rs:183,194-202`. Each log batch filters the whole buffer again. Up to 20,000 lines are cloned, each with a stripped plain
  copy, also with an empty filter. The new `Rc` drops the cached widest line as well. Go sends a batch every 16 ms: a chatty container, or tail
  "All", keeps the UI thread busy. Fix: filter only the new lines and append; no plain copy without a filter.
- **F1-7** `common.rs:236`. The engine menu always checks Automatic. It tests `source != "config"`; Go sends `selected`, `env`, `context`,
  `default` or `probe`, never `config`. Pick `colima`: Automatic stays checked. Web tests `source === 'selected'`. Fix: same test.
- **F1-8** `common.rs:177-184`, called at `overview.rs:255`, `detail.rs:662`. Sparklines lose their scale: each uses its own highest sample
  (at least 1). Web passes a maximum for the engine charts and the container memory chart: `cpus * 100`,
  total memory, or the container's limit. Flat memory at 1% of the limit draws a full chart, next to a bar at 1%. Fix: take a `max`.
- **F1-9** `overview.rs:421-437`, `panel.rs:333-350`. Enter and double click open the wrong tab. The overview table sets no `on_open`, so both
  open Overview; web opens Logs (`ContainerTable.vue`). In the side list Enter opens Overview; web `openRow` opens Logs. The specs assert only
  that the detail shows. Fix: open Logs in all three.

## Minor

- **F1-10** `store.rs:272-279`. List keys carry no engine; web keys include `context|host`. After a switch the old engine's containers show under
  the new engine's name until the re-read lands, and stay if it fails (F1-5 hides that error).
- **F1-11** `overview.rs:372-374`. Plain name order: `box-10` before `box-2`. Web uses `compareNatural`; `containers.rs` already uses
  `kira_i18n::collate::natural_cmp`.
- **F1-12** `overview.rs:313-315`. An overview link keeps the panel search. Search "web" in Containers, click Images in the overview: images stay
  filtered by "web". Web `setSection` clears it. The search lives in `DockerPanel`, so the store cannot.
- **F1-13** `store.rs:560-570`. Samples outlive a stop. They go only with the container; web forgets each id that stops running. Stop, then
  start: the old CPU shows and the chart joins both runs. `gone` also walks `stats` keys only, so once `feed([])` clears `stats`, `history` of a
  removed container is never freed.
- **F1-14** `panel.rs:74`, `store.rs:609`, `detail.rs:714`. Each stats tick rebuilds the side list, which shows no stats, with a deep clone of all
  containers, and clones the open `ContainerDetail` with its raw JSON. Visible cost only with many containers.
- **F1-15** `store.rs`. A minimised window keeps the stats feed. Web unsubscribes when the document hides. Go then keeps one engine stream per
  running container for a window nobody sees. No window-visibility seam exists in the crates yet; it may need a request.
- **F1-16** `store.rs:441`, `panel.rs`. Retry and Refresh show no pending state (web disables them), and a failed `use_context` is dropped: the menu
  closes and nothing says why.
- **F1-17** `store.rs` (`errors`). A failed action's text stays until the next action on that container, also after it changed state by other means.
- **F1-18** `common.rs:313`. The engine menu opens at the mouse position. Tab to the chip, press Enter: the menu opens wherever the pointer rests.
- **F1-19** `panel.rs:290`, `panel.rs:415`, `overview.rs:402`. The "focused row becomes active" block is written three times. Belongs in `RowFocus`.
- **F1-20** `common.rs:42`. `row_height` repeats the density match of `kira-connect/src/panel.rs:367`. One reader of `row_density` belongs in
  `kira-core`, with a `primitives.md` row.
- **F1-21** `list-keyboard-docker.spec.ts:65`, `docker-module.spec.ts` (selected row). Specs lost the web's `aria-selected` check; they read a new
  `data-selected` copy. `gpui-testing.md` lists `aria-selected` as readable by selector on both clients, so the copy is not needed there. Drop
  `:aria-selected` from `ContainerRow.vue` and no spec fails. Fix: `[aria-selected="true"]` selector.

## Spec ports

Besides F1-21 no check is lost on web. Class, shadow, icon size, highlight and text-spill checks moved to two `@web` tests. `data-container-state`
is a rename. `data-tabindex` follows the table in `gpui-testing.md`; focus itself is still asserted.
On GPUI three things are now unchecked: the filter highlight, the stderr colour being the error colour (only "differs from stdout"), and menu text
staying inside its item.

## Checked, no finding

Log stream open and close order, env value masking, ANSI strip on copy, usage bar thresholds, image dates, row buttons that stop the click, disk
measure per engine, stream end on window close (Go `CloseWindowBound`). Terminal and Edit tabs and the restore banner are F2.
