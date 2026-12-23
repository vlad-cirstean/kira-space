# Review packets, stream F

| Packet | Base | Tip | Slices | Tier | Web lines | Left pending, reason |
|---|---|---|---|---|---|---|
| F-1 | 81d6743f3 | 8b852df82 (landed) | F1 project tree, new-connection dialog, create part of the file dialog, broken-file list, reorder | High | about 3,100 (`studio/project`) | All 10 specs of `studio/{connections,connection-lifecycle,tree,preconnect}`: mode tabs (C2). Full file dialog and filter, schema, credential, saved-filter and count menus: P962. Reorder and broken-file list have no spec run |
| F-2 | 8b852df82 | this commit's parent | F2 part: settings dialog shell, About, Agent, CLI tools, File types panes | High | about 1,100 | `settings-agent`, `settings-agent-notify` (5): switch mark has no `checked` (C), mode tabs (C2). `settings-file-types` mixed group: switch mixed state (C) |
| F-3 | 062397036 | 443cadfcb | F2 rest: Appearance, Advanced, Mobile access, Prompts and LLM Prompts panes, pairing, prompt host (pairing, quit, stop-work, update) | High | rest of stream F's 7,787 (all three rows) | `settings-llm-prompts` (5 of 7): `Meta+a`, wrap word-run marks. `prompts-typing` (6): browser-only, `Meta` is not `secondary` on the Linux test host. `prompts` (3 of 6): git credential dialog (C2). `settings-agent-notify` reveal (2): other streams' views and mocks. `studio/settings-apply-on-save` (8 of 11): browser-only, Cache and Api panes (no F slice), `data-state` |
| F-4 | 062397036 | 443cadfcb | F3: approvals dialog, card, toast, database query and command cards | High | | `agent-claim` (3): ADE views. `approvals-payload` (2): `task.create` kind (ADE). `approvals-first-frame` (2): browser-only. `approvals-one-at-a-time` (1): dialog-body mark. `studio/approvals-*`, `dbmcp-*`, `kept-variables*`, `e2e-*`: early slice or P962 |
| F-5 | 062397036 | 443cadfcb | F4: session restore, Operations dock; `kira_studio::Tree::children` | High | | `session-restore` (3): `data-state` on checkboxes, tab strip marks, unmocked `terminal:claim`. `operations*` (10 of 27): Re-run seam, syntax colouring, browser-only selectors and styles, bottom pane opens at 100px, rows below the fold. `running-ops*` (4): status widget (C2) |

F1 specs now: 5 of 10. `studio/connection-lifecycle` (3): full file dialog (P962). `studio/tree` (2): saved-filter menu (P962); `mcpTables` sends `[]`, not `null` (kira-wire, a bug: see requests).

Deviations from the web, for review:

- Dialogs have no header hue band or "more below" divider.
- Approval statements show as sent: no formatted toggle, no kept-value highlights, URL not tokenised, no review-result footer option, no user-input panel (needed inputs block Approve).
- `db.exemption`, `db.response`, `exec.response` and `script.run` kinds are not registered: Deny only.
- Restore does not open a restored agent's ADE board session, and gives unsupported options no tooltip.
- Operations has no Re-run, no automation-run rows, no syntax colouring; "show background" is not persisted.

Waiting on the join: the connection menu's "Schema (DDL)…" item needs `kira_studio::sql::OpenSchema` (stream B), then `Actions::run` from `kira-connect/src/menu.rs`.
