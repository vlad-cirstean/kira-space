# Review packets, stream F

| Packet | Base | Tip | Slices | Tier | Web lines | Left pending, reason |
|---|---|---|---|---|---|---|
| F-1 | 81d6743f3 | 8b852df82 (landed) | F1 project tree, new-connection dialog, create part of the file dialog, broken-file list, reorder | High | about 3,100 (`studio/project`) | All 10 specs of `studio/{connections,connection-lifecycle,tree,preconnect}`: mode tabs (C2). Full file dialog and filter, schema, credential, saved-filter and count menus: P962. Reorder and broken-file list have no spec run |
| F-2 | 8b852df82 | this commit's parent | F2 part: settings dialog shell, About, Agent, CLI tools, File types panes | High | about 1,100 | `settings-agent`, `settings-agent-notify` (5): switch mark has no `checked` (C), mode tabs (C2). `settings-file-types` mixed group: switch mixed state (C) |
| F-3 | 062397036 | 99c45e7ce | F2 rest: Appearance, Advanced, Mobile access, Prompts and LLM Prompts panes, pairing, prompt host (pairing, quit, stop-work, update) | High | rest of stream F's 7,787 (all three rows) | `settings-llm-prompts` (5 of 7): `Meta+a`, wrap word-run marks. `prompts-typing` (6): browser-only, `Meta` is not `secondary` on the Linux test host. `prompts` (3 of 6): git credential dialog (C2). `settings-agent-notify` reveal (2): other streams' views and mocks. `studio/settings-apply-on-save` (8 of 11): browser-only, Cache and Api panes (no F slice), `data-state` |
| F-4 | 062397036 | 99c45e7ce | F3: approvals dialog, card, toast, database query and command cards | High | | `agent-claim` (3): ADE views. `approvals-payload` (2): `task.create` kind (ADE). `approvals-first-frame` (2): browser-only. `approvals-one-at-a-time` (1): dialog-body mark. `studio/approvals-*`, `dbmcp-*`, `kept-variables*`, `e2e-*`: early slice or P962 |
| F-5 | 062397036 | 99c45e7ce | F4: session restore, Operations dock; `kira_studio::Tree::children` | High | | `session-restore` (3): `data-state` on checkboxes, tab strip marks, unmocked `terminal:claim`. `operations*` (10 of 27): Re-run seam, syntax colouring, browser-only selectors and styles, bottom pane opens at 100px, rows below the fold. `running-ops*` (4): status widget (C2) |
| F-6 | e172fe042 | this commit's parent | F2, F4 open work: git credential prompt, dirty-settings question, Cache and Api panes, Re-run, command colours, leaf twisty, double toggle on Enter, spec ports | High | | See "F specs after F-6" |

F specs after F-6 (`studio/approvals-*` excluded, early P962): 121 pass, 26 fail. `studio/connections`, `preconnect`,
`session-restore`, `prompts`, `mobile-access` and `studio/settings-apply-on-save` pass whole.

| Failing | Count | Needs |
|---|---|---|
| `agent-claim` | 3 | ADE session views (E) |
| `approvals-payload`, `prompts-typing` Mod+Enter | 4 | `task.create` approval kind (E) |
| `approvals-first-frame` | 2 | browser only |
| `operations`, `operations-db` dock width | 2 | frame marks (C, requested); `margin-bottom` is browser only |
| `running-ops-db` | 3 | status widget (C2) |
| `settings-agent-notify` reveal-terminal | 1 | Runs view |
| `settings-capture` | 5 | `CapturePane`, wave 2 |
| `studio/connection-lifecycle`, `studio/tree` | 5 | full file dialog, saved-filter and credential menus (P962) |
| `studio/settings-cache` usage | 1 | pushed engine frame in the test host (C, requested) |

For review:

- `kira-data` serves `RerunStatements`: a console opens with an empty editor and runs the logged statements.
- `EditorLanguage::of_connection` and `::highlights` are new shared seams (`primitives.md`).
- Cache pane asks `cache:stats` when it opens and after Clear; the web follows pushes, so GPUI figures do not move meanwhile.
- `packages/workbench` `OpLogPanel.vue` gained `data-tabstop`, so one spec reads the tab stop on both targets.

Deviations from the web, for review:

- Dialogs have no header hue band or "more below" divider.
- Approval statements show as sent: no formatted toggle, no kept-value highlights, URL not tokenised, no review-result footer option, no user-input panel (needed inputs block Approve).
- `db.exemption`, `db.response`, `exec.response` (studio, early P962) and `task.create` (ADE) kinds are not registered:
  Deny only. `script.run` likewise.
- Restore does not open a restored agent's ADE board session, and gives unsupported options no tooltip.
- Operations has no automation-run rows.
