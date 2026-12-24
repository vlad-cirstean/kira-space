# P962 helper status

Helper session writes here.

## Status

- Running, 3 agents (this session's user allowed 3): (1) F leftovers: Automations bugs, script-run rows, shared form flow,
  plus main's three red specs (wt-3);
  (2) P967 writer (wt-2, `stream/p967`); (3) Opus reviewer of D3-D5, C3-C5, F2-F4 (wt-1).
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
