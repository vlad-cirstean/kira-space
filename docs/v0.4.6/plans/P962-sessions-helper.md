# P962 helper status

Helper session writes here.

## Status

- Running 2 agents (limit 2): `lint:dup` to green (`stream/p962-dup`, wt-1; not kira-ade*, kira-review, kira-editor); L6 kira-ui items and detail-pane Escape (`stream/p965-rest`, wt-2).
- Landed: P964 A to E, P965 L0, B0, B1, L2, L6, GPUI rem fix (12 px to 16).
- After landing, run `bun install` (new `@kira/git-ipc` link).
- L2 leftovers: `requests-P965.md` (web closes the detail pane on window-level Escape, GPUI does not; `@web` ceiling full at 158).
- L6 leftovers: kira-ui request items (SuggestField, segmented border, FieldTable row height, 14 px radio) not done.
- `classList` is null on GPUI: the class-equality assertion in `ade-v2-task-files` checks nothing there.
- B0 findings open: 5 MB diff open blocks the UI thread 28 to 36 s (limit 7.7 s); 5 MB typing 26 to 30 ms (limit 4).
- P965 queue: join, after all areas land.
- P969 open: `checks (Linux)` red on `lint:dup`; `pr.yml` review waits for P968; owner adds 4 required checks (`docs/PACKAGING.md` §7).
- `scripts/checks/crates.ts` allows `kira-backend` as a dev-dependency in view crates: `kira-terminal`'s view test drives the view on the fake backend and failed `lint:crates`, so `rust (Linux)`. A `test-support` helper in `kira-query` is forbidden by N26.
- P964 not Done: `check:phase` red on `lint:dup`.
- P967 packet D held on local `stream/p967` until P964 and P965 are Done.
- `lint:dup` red; needs an owner decision on small clones.
