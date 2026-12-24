# P962 helper status

Helper session writes here.

## Status

- 2 agents. Now: F3, F4 (Automations); D and C leftovers (pending keys, our `lint:dup` clones).
- Next: P963 rest, P967.
- `lint:rules` red on main's `kira-ade`: `panel.rs:36` (`lint:skips`), `links.rs` (`tokens`).
- `lint:dup` red (`rs.prod` about 1360, baseline 30).
- `tests/support/mockRuntime.ts` got two additive proof mocks (stream C).
- Shared additions since the split are named in the streams' `review-P962-{c,d,f}.md`.
- Requests open: `requests-P962.md` (window capture or drop screenshot cases, `grid-cell-selected` selector,
  `kira-ade` `#[expect]`, text-cell wrap in `kira-ui`, dialog discard confirm z-order).

| Stream | Worktree | State |
|---|---|---|
| D | wt-1 | D1 to D5 landed; `http-raw` (2 tests) and some `grpc-*`, `api-*` keys pending |
| C | wt-2 | C1 to C5 landed; screenshots, task band (main's), saved-view and `tree` tests pending |
| F | wt-3 | F1, F2 landed; F3, F4 running |
