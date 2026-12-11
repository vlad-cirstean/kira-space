# P873 and P874 batch (owner: run phases in parallel)

Streams run beside P872 Part 2 (chapter worktree `v0334`, Sonnet implementer). P875 and P876 wait
for P872 Part 2 (P875 same files) and for the others (P876 touches tests broadly).

| Stream | Phase | Worktree | Branch | Base |
|---|---|---|---|---|
| D | P873 task colours, recurrence | `v0334-p873` | `p873-d` | `1db51dcd0` |
| E | P874 status bar widgets | `v0334-p874` | `p874-e` | `1db51dcd0` |

No ordering dependency: D owns task colour tokens and recurrence code, E owns status bar widgets.
Each stream's Opus plan states its own file-ownership table and must name any file the other stream
or P872 Part 2 may touch. Allowed shared files (additive hunks): i18n catalogs, registries, route
tables. Visual baselines are not re-recorded locally; PR CI re-records them. Streams never push.

Landing: rebase each stream onto the chapter branch after P872 Part 2, regenerate bindings, rerun
changed specs.
