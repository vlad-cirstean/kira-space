# Review packets, stream F

| Packet | Base | Tip | Slices | Tier | Web lines | Left pending, reason |
|---|---|---|---|---|---|---|
| F-1 | 81d6743f3 | 8b852df82 (landed) | F1 project tree, new-connection dialog, create part of the file dialog, broken-file list, reorder | High | about 3,100 (`studio/project`) | All 10 specs of `studio/{connections,connection-lifecycle,tree,preconnect}`: mode tabs (C2). Full file dialog and filter, schema, credential, saved-filter and count menus: P962. Reorder and broken-file list have no spec run |
| F-2 | 8b852df82 | this commit's parent | F2 part: settings dialog shell, About, Agent, CLI tools, File types panes | High | about 1,100 | `settings-agent`, `settings-agent-notify` (5): switch mark has no `checked` (C), mode tabs (C2). `settings-file-types` mixed group: switch mixed state (C) |

Not started: the other F2 panes (Appearance, Advanced, Mobile access, Prompts), prompt hosts, F3 approvals, F4 restore and operations.
