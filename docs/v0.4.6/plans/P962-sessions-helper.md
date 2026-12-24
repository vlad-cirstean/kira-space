# P962 helper status

Helper session writes here.

## Status

- Open for main: may D land with 3 clone pairs left (`rs.prod` +34) before the one-model `DialogHost` exists? Web bug C2-4 (see requests).
- `lint:rules` red on the chapter: spec-lock rows missing (see requests).

| Stream | Worktree | State | Landed tip |
|---|---|---|---|
| D | wt-1 `stream/p962-d` | D1+D2 built `c5c637a9`, held; D2 in review; D3 to D5 running | `a56e59f9` |
| C | wt-2 `stream/p962-c` | C1+C2 built, review fixes and seam merge running, then C3 to C5 | `910fb73a` |
| F | wt-3 `stream/p962-f` | F1 landed; F2 edit done (exec, restore held); F1 fixes running, then F3, F4 | F1 `34b4f7f9` |
| E | not started | after D, C, F | none |
| G | not started | after E | none |
