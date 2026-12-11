# v0.3.34 code review round 1 result

All five findings verified real and fixed. Nothing still open.

- R1-01: `appwire.Build` reads `runs.AdoptedIDs()` before `StartAdopted()` empties the queue, so
  `PruneMasks` keeps adopted runs' `run-mask` rows. `TestHeadlessScriptSurvivesUpdate/keep running`
  now runs two quit-and-adopt cycles; it failed before the fix (secret unmasked after the second
  adopt).
- R1-02: `reattachScripts` calls new `Host.StopScript` on a non-`ErrGone` reattach error (SIGKILL
  through new `client.Client.Signal`, row deleted). `ScriptBackend` kills the started session and
  deletes its row when `open` fails.
- R1-03: one limit, `adewire.MaxTaskNameBytes` (bridge `adeMaxNameBytes` aliases it). A host-derived
  title is clipped to it at a rune boundary (`clipBytes`); a caller-typed title is checked by
  `checkTaskName` in both `CaptureTask` and `newTaskLink`.
- R1-04: `Host` remembers a failed script probe or start for `probeBackoff` (30 s); `ScriptMCPPort`,
  `LocalUp` and `ScriptBackend` skip the runner meanwhile and fall back in process.
- R1-05: removed `PlanCard.tuiSessions` and its unused `Session` import; fixed the `ui.md` and
  `ade-board.md` lines.
