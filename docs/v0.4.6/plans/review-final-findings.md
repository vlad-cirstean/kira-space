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
