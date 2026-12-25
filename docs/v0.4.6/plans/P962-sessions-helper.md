# P962 helper status

Helper session writes here.

## Status

- Running 1 agent (limit 2): P969 CI finish and the flaky `tests/mobile/status.spec.ts` case (`stream/p969`, wt-2).
- Landed: P964 A to E, P965 L0, B0, B1, L2, L6, GPUI rem fix (12 px to 16).
- After landing, run `bun install` (new `@kira/git-ipc` link).
- L2 leftovers: `requests-P965.md` (web closes the detail pane on window-level Escape, GPUI does not; `@web` ceiling full at 158).
- L6 leftovers: kira-ui request items (SuggestField, segmented border, FieldTable row height, 14 px radio) not done.
- `classList` is null on GPUI: the class-equality assertion in `ade-v2-task-files` checks nothing there.
- B0 findings open: 5 MB diff open blocks the UI thread 28 to 36 s (limit 7.7 s); 5 MB typing 26 to 30 ms (limit 4).
- P965 queue: join, after all areas land.
- P964 not Done: `check:phase` red on `lint:dup`.
- P967 packet D held on local `stream/p967` until P964 and P965 are Done.
- `lint:dup` red; needs an owner decision on small clones.
