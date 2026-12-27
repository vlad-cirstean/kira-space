# Final review findings

Base `f88b99de59`, tip `6c0f575a77`. Scope: P973 review fixes, P975, P976, CI fixes after them.

No critical finding. One medium, four minor.

## Medium

1. **A quit during an orchestrator restart leaves the task stopped with nothing said.**
   `apps/kira-space/internal/ade/supervise.go:113-130` (`superviseCrash`). Dimension: correctness.
   The crashed session's row is already stopped and out of `Tracker.byRecord`, so `MarkQuit`
   (`ade/tracker.go:1504`) never marks it for restore. The quit then ends `open`, `Abort` deletes the
   fresh replacement row, so that one is not offered either. The new `b.quit.Err() == nil` guard
   skips `giveUpOrchestrator`. Result at next start: no agent, no restore offer, no "needs you",
   and a timeline whose last line says the orchestrator was restarted. Before the guard the user
   got a message, wrongly worded but visible.
   Fix direction: keep the quit from counting as a give-up, but leave a durable trace the next start
   acts on: mark the crashed row for the restore offer, or have the next start settle a restart
   event that no session start followed. The supervise flow test asserts only that no message
   exists after the restart; it should also assert the offer.
   Found by reading; not reproduced.

## Minor

2. **Stderr drain keeps the wall-clock cut the new row forbids.**
   `apps/kira-space/internal/preconnect/supervisor.go:507` (`drainStderr`). Dimension: duplication.
   `SetReadDeadline(now + stderrDrain)` after exit is the pattern `internal/drainread` replaces, and
   `primitives.md` says "never a wall-clock close after the exit". Older than the base; loss is
   unlikely, since the reader only feeds a tail in memory. Move it to `drainread`, or name the
   exception in the row. The row has no guard family, so nothing catches the next copy.
3. **SPEC and plan say a right or middle press leaves a popover open.**
   `docs/v0.4.6/SPEC.md:461` ("Seen, not changed") and `plans/P976.md:163`. `5c6d8298cb` made both
   close it. Correct the Result before it is folded into history.
4. **"vendored `gpui-component`" is stale.** `docs/architecture/known-open-items.md:10`. The crate is
   now a published release plus patch files.
5. **Runner doc misstates when the group is killed.** `docs/architecture/runner.md:33` says the kill
   comes once `DrainGrace` passes "with output still open". `Session.finish`
   (`internal/runner/daemon/session.go:404-409`) kills on the pumps not being done, which also covers
   output fully read but still being journaled to a slow disk. Behaviour is older than the base;
   correct the sentence.

## Checked, nothing found

- Patched crates: expanded trees equal the old tracked `vendor/` apart from one reworded comment,
  upstream-only files and the dropped `KIRA-PATCH.md`. `patched-crates.sh verify` passes.
- `drainread`, `ptyfile`, runner daemon and terminal pumps: timer and cut races, late-cut data loss,
  close-on-exec, double close.
- Sidecar give-up path, board teardown order, wait on a window end.
- Popover and menu closing for left, right and middle press; callers of `point_popover`.
- `scripts/checks`, guard families, exemptions, CI cache keys, UI spec changes.

Nothing was built or tested.

# P977 review

Base `14b41568ee`, tip `bf20e841ac`. Whole diff read, `e9d19ded32` included. No critical finding.
No merge changes behaviour or look. One medium, two minor.

## Medium

6. **Isolated run misses the tightest frame-gap budgets.**
   `apps/kira-space/playwright.gpui.config.ts:37` (`TIMED`). Dimension: correctness of the test gate.
   Only `studio/console-large-result.spec.ts` (500 ms) is isolated. `studio/slick-grid.spec.ts` uses
   the same probe with a 150 ms budget at lines 115, 132 and 133 (`selectAllWithin`,
   `expectResponsive`) and still runs in the parallel pass on all workers. The stated cause (a
   neighbour's CPU use read as an app stall) applies there more, so these two tests can still fail in
   CI. Fix direction: move both tests to a timed spec that `TIMED` matches, or tag timed tests and
   select by tag. Keep the budgets. Found by reading; no failure seen.

## Minor

7. **`kira-query/src/mutate.rs` is a dead file: delete it.** cargo-shear is right. `3b4d1a866a`
   dropped `mod mutate` and its tests, and the plan of P971 said to delete the file; the deletion was
   missed. No `mod` or `#[path]` names it, so it is never compiled. `Mutation` and `Optimistic` have
   no other user. `swr-core` stays: `client.rs` and `key.rs` use it.
8. **`kira-studio/src/proof.rs` is an empty module: delete it and `pub mod proof;`**
   (`kira-studio/src/lib.rs:28`). cargo-shear is right. The file holds one doc line, unchanged since
   `a908e7cae1` declared it. Proof content lives in `kira-data/src/proof/`. No `kira_studio::proof`
   user exists.

## Merges checked, all equivalent

- `irreversible`: `join_sentences` joins non-empty parts with one space, as the old `format!` did.
- `Entry` builder: ids, icons, hints, swatches, disabled state and order kept.
- `EngineError::local`, `filled`, `where_parts`, `shown_row`, `cell_value`: same results.
- `step_key_value`: the NULL difference between console and key view is kept by its flag.
- `worded_copy_button`: keys, sizes, variants kept. An empty workflow source copies nothing, since the
  button is disabled.
- Row menu default: console and step view as before; document view keeps its own.
- `ReposPage` on `DraftPage::leave`: same question, window, order of drop, `then` and notify.
- History rows, `FileCell`, `number_field`, `data_of`: same styles and children; only setter order of
  independent properties moved.
- `named_value_chip`: same data font, ellipsis and skipped empty label.
- Editor `face`: `DATA_FONT` converts through `style::data_font()`, the same family.
- Guards have rows. `test-ui-gpui.sh`: both passes run, either failure fails the job, the second pass
  keeps the first pass's output. CI calls it without arguments, so the split applies.

Nothing was built, linted or tested.
