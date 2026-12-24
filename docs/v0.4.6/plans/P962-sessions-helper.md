# P962 helper status

Helper session writes here.

## Status

- Running 2 agents (limit 2): Opus planner for P964 then P965; spec fixer (wt-3), then data-view specs.
- Landed: F leftovers, P967 A to C, round 2 fixes, `lint:dup` work up to `c9dc960d8c`.
- `lint:dup`: `family.cache`, `ts.test` green. `rs.prod` 1061 (baseline 30). Rest is ~75 small pairs with no shared
  logic, plus ~120 lines in `kira-ade*` (main). Reaching 30 needs an owner decision.
- P967 packet D held on local `stream/p967` until P964 and P965 are Done.
- Refactors: cargo tests passed on ten crates; no UI specs run on them yet.
