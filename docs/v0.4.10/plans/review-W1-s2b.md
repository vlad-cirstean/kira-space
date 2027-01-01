# Review 1, wave 1, session 2: P1006

Base `10f79c3b78`, tip `c80d108b6d`. Area: all P1006 commits: `tools/trials/**`, CI job `trials`, duplication exemption
E5, results in `P1006.md`, row P1006, its lines in `requests-W1.md`. Trial code removed by `c80d108b6d` was read at its
parent.

All findings come from reading source, plans and the logs of CI runs 53119273301, 53122217223 and 53124608902. Nothing
was built or run. Paths under `tools/` and `internal/` are in `apps/kira-space/`.

Counts: 1 important, 5 minor.

## Important

### 1. T6 fallback is called planned, but nothing can carry the key that way

`P1006.md:301`, `P1006.md:357`, `SPEC.md:214`, `requests-W1.md` (P1018 key route). Until the owner answers, the Go
program that stays reads the keychain and passes the key to the app. "Both fallbacks work without the missing answer, so
P1022 is not held."

The landed design does the opposite:

- `internal/door/in.go:10`: `LifeStart.Key` goes from core to block. No method in `internal/door` returns a key.
- `P1016.md:109` and `docs/architecture/data-program.md:30`: `kira-data` never reads a keychain.
- `P1016.md:249`: P1022 "owns key read", so the core reads it.
- `P1018.md:264` describes the direct read only. `requests-W3.md:54` notes that `P1018.md` lacks the fallback.
- No request or plan gives session 2 the Go half.

Order is a problem too. `kira-data` answers `DoorLife.Start` first and every other call waits. Start needs the key. So a
key call added as a normal method cannot be answered before Start.

Failure: owner has not answered when P1022 starts. P1022 deletes the Go core, the only reader left. On macOS the app has no
key: stored passwords do not open, or Start waits for a key that only its receiver could supply.

Also untested: `kira-data` is a new ad hoc signed program, so it is likely not in the item's access list and prompts like
the Rust app would. Then the fallback avoids no prompt. This is inference, not measured.

Direction: name owner, phase and door step for the Go read (key read before or inside Start, answer carries it to the
core), and change the "never reads a keychain" rule with it. Or hold P1022 on the owner's T6 answer and say so in the row.

## Minor

### 2. Button "Shell" measures the setup P1006 itself rejected

`tools/trials/proc/src/main.rs:77` still gives the shell a throwaway controlling terminal, drops its output and sends
stderr to null. `P1006.md:553` says that terminal is not good enough and the probe needs a new session without one.

Failure: owner runs step 8 (`P1006.md:351`). With an insecure `fpath` folder the app shows "no answer within 5s", though
P1019's probe would answer. Without one it passes and says nothing about P1019's probe. Open item 1 of the row closes on a
wrong measurement.

Direction: start the probe as P1019 will, before the owner gets the artifact. Or drop step 8 and check it at P1029.

### 3. T6 CI pass is wider than what ran

`P1006.md:637` against the plan at `P1006.md:286`. `tools/trials/mac/tests/macos.rs:26`.

- "Own test item round trip" never ran and is not listed as skipped. The only item is made by the Go peer. No CI run shows
  `generic_password` returning bytes on macOS.
- Missing is shown to differ from refused. Locked never occurred on macOS; `tests/vault.rs:77` tests the code mapping only.
- With prompts off the result was `-25293`. `mac/src/lib.rs:56` maps it to `Refused`, the same as a person pressing Deny
  (`-128`). Nobody was asked. The name for that case, `Locked`, expects `-25308`.

Failure: P1018 copies the mapping. A start with no prompt possible tells the user they refused access, and a caller that
does not retry after a refusal stays without passwords.

Direction: correct the row, add the round trip as a Rust-made item, tell P1018 that `-25293` does not prove a person's
refusal.

### 4. `P1018.md` still orders the key replacement P1006 forbids

`P1018.md:264`: "Wrong length: deleted and made new." `P1006.md:305` and `requests-W1.md` forbid it while encrypted values
exist. The request is right, the plan text was not changed.

Failure: a writer follows the plan. An item of wrong length is deleted and every stored password is lost for good.

Direction: change the plan line before P1018's key code is reviewed against it.

### 5. T4 "Every call of today's code: pass" leaves out container recreate

`P1006.md:611`. The trial creates containers from image, command and labels. Today's recreate
(`internal/docker/edit_apply.go:588`) sends the inspected `Config`, `HostConfig` and `NetworkingConfig` back in the create
call. That round trip through the `bollard` types was never run.

Failure: P1026 trusts the pass. A field the library's types do not know is dropped on inspect, and the recreated container
silently loses that setting. P1006's advice to decode inspects raw covers reading, not the create body.

Direction: narrow the row, and ask P1026 for a recreate test that compares the raw inspect before and after.

### 6. T1 memory row passes a bound it does not meet

`P1006.md:493`: criterion is 4 MiB plus one frame, heap growth is 4,283,588. With a 32 KiB frame the bound is 4,227,072.
Only the buffered count (4,194,304) meets it. `crates/kira-runner-proto/tests/memory.rs:70` allows 512 KiB more.

Failure: none in use, the excess is 55 KiB. The record claims more than was measured.

Direction: say that the bound holds for buffered data and that heap has 512 KiB of slack.

## No finding

- **Verdicts.** T1, T2, T3 and T5 go verdicts are supported by their tests and logs. T4's go holds with finding 5. The SQLite
  lock times, the `compinit` failure on arm64 and the 42 of 42 opened values match the CI logs.
- **Start lock.** P1006's finding that all starts share one lock is recorded for P1033 in `P1017.md:345`.
- **Secrets.** Key type has no `Debug` or `Display`. Key and values are never printed. Writes go only to the trial's own item,
  not to the real one. The artifact holds the built app only. A search of run 3's macOS log for tokens, passwords and private
  keys found masked values only.
- **CI job.** `trials` runs on `workflow_dispatch` only, skips on pull requests, has `contents: read`, uses no secret and no
  other job needs it.
- **Exemption E5.** Limited to `tools/trials/**`, and its reason says when to drop it.
- **Duplication.** Nothing real. The multiplexer moved to `kira-runner-proto`, no second copy is left.
