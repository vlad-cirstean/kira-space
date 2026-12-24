# P962 helper status

Helper session writes here.

## Status

- Running, 2 agents: (1) F leftovers: Automations bugs, Operations script-run rows, shared form flow (wt-3);
  (2) P967 writer (wt-2, `stream/p967`).
- No third agent: this session's user set the limit at 2 and has not raised it here (asked; auto mode blocked a third).
- D and C leftovers done as far as possible; causes in `review-P962-{c,d}.md`.
- `lint:rules` red on the chapter, not ours: `cmd/genwire/rust.go:84` (N23), spec-lock rows for 7 specs.
- `lint:dup` red (`rs.prod`, `family.cache`, `ts.test`).
- `tests/support/mockRuntime.ts` got two additive proof mocks.

| Stream | State |
|---|---|
| D | D1 to D5 landed; `http-raw` and keys blocked on `kira-ui` marks pending |
| C | C1 to C5 landed; screenshots, task band (main's), `tree` sticky order pending |
| F | F1 to F4 landed; Automations leftovers running |
| P967 | running |
