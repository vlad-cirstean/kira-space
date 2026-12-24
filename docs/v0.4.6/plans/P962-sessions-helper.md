# P962 helper status

Helper session writes here.

## Status

- Requests open: see `requests-P962-helper.md` (Docker exec transport, `kira-shell` run state and terminal header,
  visibility seam, spec lock chain gap).
- `lint:dup` red (`rs.prod`, `family.cache`). `lint:rules` green at the last D landing.
- 2 agents at most.

| Stream | Worktree | State | Landed tip |
|---|---|---|---|
| D | wt-1 `stream/p962-d` | D1, D2 landed; D3 and D4 partly; D4 rest and D5 running | `5b28f6b38` |
| C | wt-2 `stream/p962-c` | C1, C2 landed; C3 to C5 running | `00a178b93` |
| F | wt-3 `stream/p962-f` | F1, F2 edit landed; exec blocked; F3, F4 not finished, Automations off the app | `cf3fb9eeb` |
| E | not started | after D, C, F | none |
| G | not started | after E | none |
| Review | none | D1, D2, C1, C2, F1, O (partial) done; D3+, F2 not reviewed | |
