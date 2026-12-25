# P962: port audit, web app against GPUI app

Which Vue features never reached the GPUI app. Read from source at `5ffc0e54ad`; no build and no spec was run.

- Web prefixes: `W/` is `apps/kira-space/frontend/src/`, `P/` is `packages/`.
- GPUI prefix: `K/` is `apps/kira-space-gpui/crates/`.
- Size: S under half a day, M one to two days, L more.
- Only functional gaps are rows: something the web does and GPUI does not, or does differently. Looks are out.
- Left out on request: MCP prepared-items tab.

## Method

1. Compared by script: message keys, testids, wire methods, shortcut ids, menu ids, palette commands.
2. Traced candidates with `codegraph_explore`, then read both sources. Rows below are read on both sides.
3. Dropped testids and ids that GPUI builds at runtime with `format!`.

Results of step 1:

- Wire: 14 methods called by the web have no GPUI caller. 12 are proof screenshots, 2 are history `Adopt`.
- Shortcuts, menu ids and palette commands: every id has a GPUI user. Rows B2 and G4 lack the list move keys in one list.
- Messages: 332 keys are used by the web and not named in Rust. Most are tooltips and accessible names.

## Packages

Packages share no file. Two orders: D before E1, and D3's call sites after B.

| Package | Crates | Rows | Size |
|---|---|---|---|
| A Git | `kira-git`, `kira-git-state` | 11 | M (A2, A7 are M, rest S) |
| B Data | `kira-data` without `proof/` | 8 | M |
| C API client | `kira-api` | 6 | M |
| D Tabs and inputs | `kira-ui`, `kira-core` | 3 | M |
| E Automations and Docker | `kira-ops` | 2 | M, E1 after D |
| F Proof screenshots | `kira-data/src/proof/`, `kira-app` | 1 | L, blocked on owner |
| G ADE | `kira-ade`, `kira-review-window`, `kira-markdown` | 5 | M |

### A: Git

| Id | Gap | Web | GPUI | Size | Files |
|---|---|---|---|---|---|
| A1 | Pull request facts are not re-read on window focus | `P/git-ui/src/App.vue:1165`, `P/git-ui/src/state/changeRequests.ts:150` | `K/kira-git-state/src/change_requests.rs:223` `sync_focus` exists, no caller | S | that file, `K/kira-git/src/view.rs` |
| A2 | Branch picker row: no pull request badge that opens the request, no inline rename, no "Checked out in" path. Rename dialog in the ref menu exists | `P/git-ui/src/components/RefsPopoverBranches.vue:104,163-200` | `K/kira-git/src/refs_popover.rs:545-580` | M | `refs_popover.rs` |
| A3 | Tag row: no annotated or lightweight mark, no annotation subject, no copyable target commit | `P/git-ui/src/components/TagList.vue:95-107` | `refs_popover.rs`, `Tab::Tags`: icon and name only | S | `refs_popover.rs` |
| A4 | Stash row: no `stash@{n}`, Auto badge, origin, base commit, untracked flag, file count or age. Same-message stashes look alike | `P/git-ui/src/components/StashRows.vue:63-125` | `refs_popover.rs`, `Tab::Stashes`: message and branch | S | `refs_popover.rs` |
| A5 | Refresh does not say that history changed on disk | `P/git-ui/src/components/RefreshButton.vue:20-80` | `K/kira-git/src/toolbar.rs:150` | S | `toolbar.rs` |
| A6 | "Reveal in graph" with no graph tab open does nothing; web says why | `P/git-ui/src/components/review/ReviewCommitRow.vue:93-105` | `K/kira-git/src/review_commits.rs:434` drops the `bool` of `reveal_in_graph` | S | `review_commits.rs` |
| A7 | Review files: no line saying what the open diff compares (never reviewed, unchanged, changed since, snapshot gone) | `P/git-ui/src/components/review/ReviewFilesPane.vue:134-150` | absent from `K/kira-git/src/review_files_pane.rs` and `K/kira-git-state/src/review_files.rs` | M | both |
| A8 | Review comments pane: no warning on a comment whose lines were removed or history rewritten. Editor thread has it | `P/git-ui/src/components/review/ReviewCommentsPane.vue:69-84` | `K/kira-git/src/review_comments_pane.rs` `row()` ignores `comment.anchor` | S | `review_comments_pane.rs` |
| A9 | No-repository panel: no Retry, no error of a failed pick, no list of choices | `P/git-ui/src/components/NoRepositoryPanel.vue:60-96` | `K/kira-git/src/chrome.rs:84-94` | S | `chrome.rs` |
| A10 | "Alt-click to load everything" is not told, though it works; Fetch does not name its target or say why auto-fetch stopped | `P/git-ui/src/components/AppToolbar.vue` | `K/kira-git/src/view.rs:1424`, `toolbar.rs` | S | `toolbar.rs`, `view.rs` |
| A11 | File tree does not announce that it caps rows. Low confidence: GPUI may not cap | `P/git-ui/src/components/FileTree.vue:185-200` | no hit | S | find the cap first |

### B: Data

| Id | Gap | Web | GPUI | Size | Files |
|---|---|---|---|---|---|
| B1 | Key-value row menu lacks Download, Edit value and Delete | `W/studio/views/shared/keyvalue/menu.ts:41-79` | `K/kira-data/src/keyvalue/rows.rs:139-161` | S | `keyvalue/rows.rs`, `keyvalue.rs` |
| B2 | Grid columns menu: no Alt+Up or Alt+Down reorder, no reason on the locked primary key, no loading state | `W/studio/views/grid/ColumnsMenu.vue:120-131,188,200` | `K/kira-data/src/grid/columns.rs:148-300`, pointer drag only | S | `grid/columns.rs` |
| B3 | Pending SQL preview: a failure is put in the SQL editor as if it were SQL; no loading state, no "No pending changes" | `W/studio/views/grid/PreviewCommandPanel.vue:143-158` | `K/kira-data/src/grid/preview.rs:68-95` | S | `grid/preview.rs` |
| B4 | Disabled Add row gives no reason; Delete row never names masked preview or lost connection | `W/studio/views/grid/DataToolbar.vue:80-125` | `K/kira-data/src/grid/tools.rs:390,512` | S | `grid/tools.rs` |
| B5 | Grid, document and stream cells do not say that a value was cut at 64 KB. User can copy a cut value unaware | `W/studio/views/shared/page/cellText.ts:14`, `shared/document/DocumentRow.vue:78`, `stream/StreamRowsTable.vue:391` | `K/kira-data/src/grid/source.rs:241` carries `truncated`; cells do not show it | S | `grid/tips.rs`, `documents.rs`, `stream/rows.rs` |
| B6 | Find bar says "rows" for documents and keeps the "filter" tooltip while filtering | `W/studio/views/shared/page/SearchToolbar.vue:41-49,232-238` | `K/kira-data/src/find.rs:276-291,360` | S | `find.rs` |
| B7 | Console Format runs on the UI thread at any size, so a large script freezes the window; web uses a worker and warns when the text changed meanwhile | `W/studio/views/console/useConsoleFormat.ts:109` | `K/kira-data/src/console/view.rs:387` | M | `console/view.rs` |
| B8 | Explain does not explain native cost | `W/studio/views/console/ExplainResultView.vue:115` | `K/kira-data/src/console/view/plan.rs:191` | S | `console/view/plan.rs` |

### C: API client

| Id | Gap | Web | GPUI | Size | Files |
|---|---|---|---|---|---|
| C1 | Saving a scratch request to a collection loses its response or call history | `W/studio/api/state/collections.ts:595,617` | no caller of either `Adopt` method; save sites `K/kira-api/src/http/view.rs:326`, `grpc/view.rs`, `http/dialogs.rs` | S | those three |
| C2 | Request tab menu lacks the incognito toggle; toolbar button exists | `W/studio/state/tabKinds.ts:101-116,263,293` | `K/kira-api/src/request/mod.rs:309` has no `menu_extras`; pattern in `K/kira-data/src/view.rs:175` | S | `request/mod.rs` |
| C3 | Save does not say why it is off, or which collection it saves to | `W/studio/views/httprequest/HttpRequestView.vue:180-187` | `K/kira-api/src/request/chrome.rs:350` always "Save" | S | `request/chrome.rs` |
| C4 | Not a gap: Space already opens a history row. A focused row with a click handler takes Space and Enter | `ResponseHistoryList.vue:91` and `CallHistoryList.vue` under `W/studio/` | `K/kira-api/src/request/history.rs` | none | none |
| C5 | Body modes have no explanation | `RequestBodyPane.vue:176-182` under `W/studio/views/httprequest/` | `K/kira-api/src/http/body.rs:233` | S | `http/body.rs` |
| C6 | Not a gap: the "Formatting" line already waits 300 ms, like web. `InlineState` of kind loading holds it back | `ui-leftovers.spec.ts`, response formatting case | `K/kira-ui/src/controls/surface.rs`, `InlineState` | none | none |

### D: Tabs and inputs

| Id | Gap | Web | GPUI | Size | Files |
|---|---|---|---|---|---|
| D1 | Double click on a preview tab does not keep it open | `P/workbench/src/components/TabStrip.vue:454` | `K/kira-core/src/tabs/store.rs:894` `promote` is called from `K/kira-git/src/file_tab.rs:196` only; `K/kira-ui/src/panel/tab_strip.rs:702` ignores the click count | S | `tab_strip.rs`, `K/kira-core/src/view/tabs.rs` |
| D2 | Shift+F10 in the tab strip opens the active tab's menu, not the focused tab's | `TabStrip.vue:288` | `tab_strip.rs:399` | S | `tab_strip.rs` |
| D3 | Typing a quote or bracket over a selection replaces it in plain inputs; web wraps it. Code editor and suggestion fields wrap on GPUI | `W/studio/views/grid/slick/editor.ts:70`, `StreamComposeMessage.vue:80,92`, `ConnectionPreconnectTab.vue:65`, `ConnectionMcpTab.vue:213`, `CommandPalette.vue:64`, `TextPromptDialog.vue:56` | logic in `K/kira-ui/src/forms/suggest/pairs.rs`, not in `forms/input.rs` | M | `forms/input.rs`, `forms/suggest/pairs.rs`. Then one-line opt-ins in `kira-data` (after B) and `kira-connect` |

### E: Automations and Docker

| Id | Gap | Web | GPUI | Size | Files |
|---|---|---|---|---|---|
| E1 | Script command and prompt field is a plain text area: no completion of `{name}`, `$KIRA_…` and built-ins, no highlight, no hover explanation. "Uses" lists names, not the value each run gets | `P/workbench/src/automations/scriptVars.ts:30-200`, `form/ScriptBodyField.vue:44-80` | `K/kira-ops/src/automations/file_tabs.rs:162,285-318` | M | `file_tabs.rs`, `vars.rs`; extend `kira-ui` suggest fields, after D |
| E2 | Container detail shows no "Recreating" state while an edit recreates the container | `P/docker-ui/src/components/ContainerDetail.vue:45,97-101` | no hit in `K/kira-ops/src/docker/detail.rs` | S | `docker/detail.rs`, `docker/edit_store.rs` |

### F: Proof screenshots

| Id | Gap | Web | GPUI | Size | Files |
|---|---|---|---|---|---|
| F1 | No copy or save of proof screenshots: this tab, all tabs, folder choose, reset and missing-folder error, reveal, "Reload is off while a screenshot runs" | `W/studio/proof/ProofScreenshotMenu.vue:43-136`, `ProofShotStatus.vue:46-73`, `useProofScreenshot.ts`, `W/studio/bridge/index.ts:404-436` | absent from `K/kira-data/src/proof/` | L | `proof/mod.rs` plus a capture seam in `K/kira-app` |

Blocked: GPUI 0.3 captures a window only under `test-support`, which `lint:crates` forbids in the app
(`P962-sessions-helper.md:17`). Owner chooses: vendor patch, operating system capture, or drop the feature.
Go methods exist already.

### G: ADE (separate; function only)

ADE look work belongs to another session. Check with it before editing `activity.rs` and `later.rs`.

| Id | Gap | Web | GPUI | Size | Files |
|---|---|---|---|---|---|
| G1 | Timeline message to the user has no "Open review" button | `W/ade/v2/details/AdeTimelineEntry.vue:64-76` | `K/kira-ade/src/activity.rs` `event_entry`: Undo, link and session only | S | `activity.rs` |
| G2 | Off-route badge has no explanation | `W/ade/v2/details/AdeTimelineRecordBody.vue:24` | badge shown, no tooltip, same function | S | `activity.rs` |
| G3 | Web links in a note, handover or preview never open; web opens them on Cmd or Ctrl+click | `W/ade/v2/notes/AdeNoteBody.vue:39`; spec `ade-v2-notes.spec.ts:210` | `K/kira-markdown/src/view.rs:197`: the `Reading` handler follows `#` anchors only, and it replaces the library's own opening. Right for file reading, where web does not open links either | S | `K/kira-markdown/src/view.rs` (new flavour), `activity.rs:356,768` |
| G4 | Later and Backlog rows cannot be reordered by keyboard (Alt+Up, Alt+Down) | `W/ade/v2/later/AdeShelfSection.vue:36` | `K/kira-ade/src/plan/later.rs:185-350`: pointer drag only, row takes no focus | M | `plan/later.rs` |
| G5 | File search does not mark a file whose matches were cut | `W/ade/v2/files/AdeFileSearchRow.vue:90` | no hit | S | `K/kira-review-window/src/files/` |

Decided, not a gap: notes are plain Markdown with a preview toggle (`SPEC.md:24`, `P962.md:138`). Web has a rich editor
with bold, italic, code, heading, list, checklist and link buttons.

## Pending cases

`scripts/checks/baselines/gpui-pending.json` lists 47 cases. Kinds:

- **Function**: GPUI lacks the behaviour.
- **Decided**: owner chose another behaviour; case needs a GPUI twin or the `@web` tag.
- **Look**: checks appearance.
- **Driver**: behaviour is in the app, or was not disproved; test host or spec cannot show it.

Reasons come from `requests-P962.md` and from reading the spec and source. No case was rerun. "Not recorded" means no
document gives a reason and reading did not settle it.

### ADE: 30 cases (29 in `ade-v2-*`, 1 in `ui-leftovers`)

| Spec | Cases | Kind | Reason |
|---|---|---|---|
| `ade-v2-notes` | 9 | 5 Decided, 1 Function, 3 Driver | Decided: Add note, refused save, own note edit, Add popover field, composer draft, all typed into a `rich-editor` part. Function: read-only body (row G3). Driver: archived chain, chain order (reads `strong`), Copy (clipboard spy and text selection need a browser) |
| `ade-v2-details-files` | 2 | Decided | Both fill the rich editor |
| `ade-v2-handover` | 1 | Decided | Fills the rich editor |
| `ade-v2-panel` note composer | 1 | Decided | Types in the rich editor |
| `ui-leftovers` notes toolbar | 1 | Decided | No toolbar in a plain editor |
| `ade-v2-archived` | 1 | Driver | Reads `[contenteditable]`, which marks do not have |
| `ade-v2-card-icons` | 1 | Driver | Hover actions use opacity; marks do not record it |
| `ade-v2-details-links` paste | 2 | Driver | `webPage`: paste event needs a browser. Paste is in `links.rs:403,1007` |
| `ade-v2-links-strip` hint | 1 | Driver | Marks have no `id` or `aria-describedby`. A screen reader on GPUI is not told the hint either |
| `ade-v2-review-deleted` | 1 | Driver | Needs window blur and focus commands |
| `ade-v2-review` dialog resize | 1 | Driver | Same. Resize edges are in `K/kira-ui/src/overlay/modes.rs:149` |
| `ade-v2-task-file-edit` | 1 | Driver | `visibilitychange` needs a browser |
| `ade-v2-review` next and previous change | 1 | Driver | Not recorded. Walk is in `K/kira-review/src/diff_view.rs:337` |
| `ade-v2-review-rereview` | 1 | Driver | Not recorded. Buttons and chords are in `K/kira-git/src/review.rs:929` |
| `ade-v2-task-files-window` | 1 | Look | Reads `class` on the header icon. Opening works |
| `ade-v2-last-said` | 1 | Look | Line clamp |
| `ade-v2-later` key position | 1 | Look | Column position; also `webPage` |
| `ade-v2-proof-chain` | 1 | Look | Markdown height |
| `ade-v2-review-since` | 1 | Look | Diff colours |
| `ade-v2-task-title-line` | 1 | Look | Long name stays in its row |

### Git and repositories: 5 cases

| Spec | Kind | Reason |
|---|---|---|
| `github-links-browser` | Driver | Not recorded. Branch menu and pull request link are in `K/kira-ade/src/plan/branches.rs:258-289` |
| `graph-blank-rows` | Driver | Helpers read box geometry and scroll through a browser |
| `modules` round trip | Driver | Spec does not mock `GitService.AppInit` |
| `repo-script-picker`, `repo-services` | Driver | Target is below the fold; `toBeVisible` on GPUI wants it scrolled in |

### Studio: 12 cases

| Spec | Cases | Kind | Reason |
|---|---|---|---|
| `proof-copy-all` | 4 | Function | Row F1 |
| `proof-window` folder and save | 2 | Function | Row F1 |
| `proof-stale` Reload | 1 | Function | Row F1 |
| `proof-task-band` | 1 | Function | Expects the `proof-shot` button first in the title bar: row F1 |
| `grid-commit-in-flight` | 1 | Function, unproven | See below |
| `tooltips` app-owned surface | 1 | Function | Wants "Primary key, always shown" on the locked column: row B2. `aria-describedby` is Driver on top |
| `tooltips` column header | 1 | Look | Measures boxes of the tooltip parts |
| `ui-leftovers` response formatting | 1 | Driver | Not a product gap (row C6). The host cannot observe the case: it timed out at 200,000 rows, and at 20,000 rows the click ended "still animating after 120 frames". Cause of the animation not found |

`grid-commit-in-flight`: `requests-P962.md:559` says a Commit click with the cell dock open left the button enabled, with
no dialog. Source refuses edits while committing (`K/kira-data/src/grid/edit.rs:319`) and disables the button
(`grid/tools.rs:465`), so the click may not start the commit at all. That would be a real fault: commit does nothing while
the dock has focus. Needs one run. Owner: package B, before its other rows.

Totals: Function 11 (8 proof, 1 note links, 1 tooltip, 1 unproven commit). Decided 10. Look 7. Driver 19.

## Not settled by reading

Text the web shows and no GPUI source names. Each is a tooltip, hint or error line, not an action. Read before porting:

- Connections: unsupported engine (`W/studio/project/connection/ConnectionEnginePicker.vue:49`), mask tags
  (`MaskRuleRow.vue:92`).
- Data: tombstone (`StreamRowsTable.vue:363`), partition filter (`StreamFilterRow.vue:217`), hide duration
  (`StreamToolbar.vue:209`), document filter and sort (`DocumentFilterRow.vue:152,170`), constraint types
  (`ConstraintsSection.vue:32`).
- API: dynamic values load error (`DynamicValuesDialog.vue:50`), clear cookie jar description
  (`RequestSettingsPane.vue:418`), kept variables (`KeptVariablesPanel.vue:58`), environment cells
  (`VariableCell.vue:103-215`).
- Copy failure in result grid, definition and error popover (`ConsoleResultGrid.vue:401`, `DefinitionView.vue:327`,
  `ErrorPopover.vue:51`).
- Docker: static address (`EditInPlaceSection.vue:416`). Operations: clear hint (`OperationsPanel.vue:341`).
- Automations: badges (`ScriptRow.vue:67`, `SmartBadge.vue:8`), nothing-to-run error (`RunScriptDialog.vue:91`).
- Approvals: message for a body that fails to draw (`ApprovalItemCard.vue:247`).
- Git: uncommitted blame line (`blameAnnotation.ts:31`), descriptions of repository settings
  (`P/git-core/src/settings/schema.ts:28-97`; web use not confirmed either).
- ADE: busy texts (`adeOps.ts:59-77`), pull request check texts (`prGlyph.ts:51-186`), setup duration
  (`needsYou.ts:432`), watch folder (`AdeReposPage.vue:451`), empty sessions filter (`AdeSessionsList.vue:90`).

Limits: a feature whose message, testid and wire call all exist on GPUI but whose behaviour differs is found only where
the code was read. Timing, focus order and screen reader output were not compared. Phone app is out of scope.

## Checked and present

Listed so nobody searches again: stream filter calendar; repository settings form; Docker log "jump to latest"; exec rule
dialog; import, export and backups of agents; ADE link paste, edit, keys and errors; review change walk across files;
multi-file diff with Go to file; script rerun error; step divergence; timeline Undo; connection, collection, column, tab,
script and repository drag; settings resets; shortcuts and menus; services gate.
