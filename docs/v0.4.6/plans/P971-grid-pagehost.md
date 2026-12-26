# P971 data grid on `PageHost`

Finding H2 of the duplication review. Crate `kira-data` only. `D` = `apps/kira-space-gpui/crates/kira-data/src`,
`W` = `apps/kira-space/frontend/src/studio/views`, `T` = `apps/kira-space/tests/ui/studio`. Planned against
`3ab3f9ee6d`, by reading: nothing was built or run. Old web app decides every difference.

## Reuse search

Read `primitives.md` (row "Paged data view (GPUI)": extend, "never a second copy of this scaffolding") and
`families.ts`. `codegraph_explore` on `PageHost`, `DataView`, `load_then`, `Paged`, `view::reconnect`, web
`runPagedLoad`, `useStaleDataStore`, `useConnectionGate`, `createPageNavigation`.

| Owner | Verdict |
|---|---|
| `D/paged.rs` `Chrome`, `PageHost` | Use. Extend: session stamp, reconnect, refresh |
| `D/paged.rs` `TurnedPages::turn_page` | Use. Same body as grid `landed`: put index back on failure, save, notify. Extend: `turned` hook |
| `D/paged.rs` `keys`, `follow`, `unexpected`, `whole_read!`, `page_fields!`, `turned_fields!` | Use |
| `D/paged.rs` `turned_host!` | Extend: takes the page field. See trap 1 |
| `D/pager.rs` `Paged` | Already used. No change |
| `D/view.rs` `outdated`, `session` | Use, from `PageHost` instead of from each view |
| `invalidated` for `grid/edit.rs` `reload_after_mutation` | No fit: `Scope::Pages`, and a failed drop must end the commit with an error. Stays |
| Guards | None covers it. None added: one site, and the trait forces the shape after the move |

No new module, no parallel owner. Update the `primitives.md` row in the commit that adds the seams.

## Traps

1. `DataView.shown` is the filtered row list, not the page. `turned_host!()` tests `self.shown`, so it compiles
   on the grid and is wrong. Make it `turned_host!(shown)` for documents and key-value, `turned_host!(rows)` here.
2. `send_read` clears `loading` after `landed`. A callback that starts a read (step back after a delete empties
   the page) would drop its own new read, and the commit would never end. Clear `loading` before `landed`.
3. `after_load` belongs to the view, not to one read: a newer read takes the waiting callbacks over. Keep it.
   A callback passed through `send_read` would be lost with the read it came with.
4. Keep the order: settle, save, notify, then the callbacks.
5. The connections observer runs before `reconnected`. With no page it has already started the read, and
   `reconnected` then sets `Idle` over a running load. Set `Idle` only when `loading` is empty.

## Behaviour differences

"Grid" and "Host" are native today; Host is `PageHost` with its three views.

| # | Case | Grid | Host | Web | Keep |
|---|---|---|---|---|---|
| 1 | Callbacks after a load | `after_load`, carried over | none | awaits `loadPage`, gets `true` or `false` | Grid, as hook |
| 2 | Connection back under a new session (tree, other window) | fresh | key-value and stream stale by own `stale`; documents fresh | stale until Reconnect or a read (`staleData.ts:16`) | Web, in the owner |
| 3 | Refresh or F5 while disconnected | plain read, fails | key-value and stream reconnect; documents read | reconnects, then loads (`refreshOrReconnect`) | Web |
| 4 | Reconnect with a page shown | drops page, then reads | same | keeps page until the new one lands, so a failed read keeps it | Web |
| 5 | Connect answers, but status is not `connected` | drops page | same | loads nothing, page and strip stay | Web |
| 6 | Reconnect pressed while already connected | connects again: Go starts a new session over the live one (`service.go:674`) | same | no connect call, only loads | Web |
| 7 | Find chord with the bar open | stays open, focuses | key-value and stream toggle through `keys`; documents stay open | toggles | Web, use `keys` in both |
| 8 | Action error at next load | stays | documents: stays | cleared by `beginOp` | Web |
| 9 | Connect call rejected | error strip | same | gate reads only `pending`, shows nothing | Native: keep, all views agree |
| 10 | Open edit when page goes stale | staged, editor closes | none | same as grid | Grid, own observer |
| 11 | Unexpected page kind, save on land, stop, count, first load | same | same | same | Host |

2 matters most: today the grid lets the user edit and commit on rows of a dead session. 2 to 6 are wrong in
documents too, so they are fixed once in the owner. 6 also hits key-value and stream today.

Not part of this work: a tab with no page loads by itself when its connection comes up, where web waits for the
button until the tab is hydrated. All native views agree. Stop button colour (`halt_button`, web red while
loading) belongs to the look work.

## Owner changes: `D/paged.rs`

```rust
// Chrome: `pub counting`, `pub read_in: Option<i64>`
trait PageHost {
    fn read_in(&self) -> Option<i64>;              // in `page_fields!`
    /// Reads the shown position again.
    fn load_here(&mut self, cx: &mut Context<Self>); // replaces `forget_page`
    fn stale(&self, cx) -> bool;                   // has_page && view::outdated(connection, read_in)
    /// Applies the position of a page that landed and stamps its session.
    fn accept(&mut self, op_id: &str, position: &PagePosition, cx) -> bool;
    /// `reload` when connected, else reconnect.
    fn reload_or_reconnect(&mut self, reload: fn(&mut Self, &mut Context<Self>), cx);
}
trait TurnedPages {
    /// Runs last, with whether the page arrived. A read may start here.
    fn turned(&mut self, _landed: bool, _cx: &mut Context<Self>) {}
}
```

- `send_read`: `loading = None`, then `landed`.
- `turn_page`: compute `landed` before `settle` takes the error; call `turned` last.
- `accept` replaces `state.apply` in the four views. The `read_in` fields and `stale` copies of `keyvalue.rs`
  and `stream.rs` go.
- `view::reconnect` (`D/view.rs:175`): already connected hands over `Ok(())` with no connect call. Browse and
  definition get it too.
- `reconnected(Ok)`: not connected, return. Page shown, `load_here`. No page, trap 5 and `load_if_due`.
- `load_here`: documents and grid `Move::to(page_index, page_size)`; key-value `here()`; stream page one,
  nothing for a batch queue (web `StreamView.vue:38`). `forget_page` goes; `drop_page` stays for
  `stream/write.rs`.

## Grid changes: `D/grid.rs`, `D/grid/{edit,tools,cell}.rs`

- `DataView` gets `chrome: Chrome`. Fields `loading`, `counting`, `reconnecting`, `refresh_key`, `find_key`, `tr`,
  `tick` go. `columns_key`, `after_load` stay.
- Methods `connected`, `stale`, `load_if_due`, `landed`, `stop`, `reconnect`, `reconnected` go. `count` calls
  `send_count`, `refresh` calls `reload_or_reconnect` over `invalidated`.
- `load_then`: extend `after_load`, clear `edit.error`, build the `Read`, `turn_page`.
- `impl PageHost`: `page_fields!`, `turned_host!(rows)`, `load_here`. `impl TurnedPages`: `show_page` is
  `accept` plus `show`, `save_view` is `save_position`, `turned` drains `after_load`.
- Subscriptions: `follow` replaces four; one `observe_in` stays for case 10.
- `edit.rs` `reload_after_mutation`, `reconcile`: unchanged. Clearing `edit.error` in `load_then` is safe there:
  the message `reconcile` takes comes from a failed drop, which starts no read.

## Commits, one writer, in this order

1. Failing specs below, each first green on web.
2. `refactor`: `loading` order, `turned`, macro field, grid onto the host. No behaviour change but case 7, grid and documents.
3. `fix`: `accept`, `stale`, `load_here`, `reconnected`, `reload_or_reconnect` for all four views; cases 2 to 6.
4. `fix`: case 8 in grid and documents. Row in `primitives.md`.

About 110 lines leave `grid.rs`, about 40 come to `paged.rs`.

## Specs

Specs run on web and on GPUI (`bun run test:ui:gpui`), so each is the parity check.

Already covered:

| Behaviour | Spec |
|---|---|
| First load, paging, count, refresh, filter error keeps page, Stop cancels by op id | `T/data-view.spec.ts` |
| Drop keeps page read-only, open edit staged, reconnect | `T/grid-connection-drop.spec.ts` |
| Newer read takes over the commit's callback | `T/grid-commit-in-flight.spec.ts:128` |
| Reload read fails, never settles on the old page | `T/grid-lost-ack.spec.ts:242` |
| Count after commit | `T/mutations.spec.ts` |
| Staged rows over sort and refresh; find over tab switch | `T/grid-staged-survive.spec.ts`, `T/tab-filter-state.spec.ts` |
| Documents, key-value, stream after a drop | `T/immediate-write-connection-drop.spec.ts`, `T/view-connection-drop.spec.ts` |

Missing, to add:

| # | Scenario | Where |
|---|---|---|
| a | Commit deletes every row of page 2: page 1 is read, commit ends, Add row is on (trap 2) | `grid-commit-in-flight` |
| b | Connection returns with another `since`: `grid-stale` stays, Commit off, no read; Reconnect reads once, sends no connect | `grid-connection-drop`; documents in `immediate-write-connection-drop` |
| c | Reconnect whose read fails: old rows and `error-strip` show | `grid-connection-drop` |
| d | Connect answers status `error`: rows and `grid-stale` stay, no read | `grid-connection-drop` |
| e | F5 while disconnected: one connect, then one read | `grid-connection-drop`; documents as in b |
| f | Next page fails: page number and rows go back, staged edits stay | `grid-staged-survive` |
| g | Find chord twice opens, then closes the bar | `tab-filter-state` |
| h | Action error strip leaves on Refresh | `grid-lost-ack` |
| i | Restored tab with no page, delayed read after Reconnect: Stop is on, one read (trap 5) | `grid-connection-drop` |

`swapSession` in `T/browse-s3-connection-drop.spec.ts:40` is the pattern for b: move it to `T/support`, do not
copy. No backend half: no Go code changes. No Rust unit test: specs reach every case.

Writer runs `check -p kira-data`, clippy and tests of `kira-data`, the specs named above and `T/tab-switch-retention`
on GPUI, new ones on web too. Extra wave-gate item: none.

## Overlap

H1 (`P971-async-action.md`) leaves data for later and does not touch `paged.rs`. L7 and L14 of the review and any
running `kira-data` look work edit the same files: run after them or in the same stream.
