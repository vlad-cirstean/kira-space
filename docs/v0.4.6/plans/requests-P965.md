# P965 requests

One line each: need, wanted owner, blocked slice, status. Only the owner edits a frozen crate.

## L4 API and variables

- `kira-ui` `SuggestField`, `form_input`, `search_field`: data font and placeholder size and inset as the web's; placeholder of the matrix new-name and filter inputs draws 1.5 px smaller and 10 px right. Looks `*variables*`, `http-request-view`. Open.
- `kira-ui` `segmented`: the web's bordered group (`grpc-tls-toggle`, response Pretty/Raw). Looks `grpc-request-view`, `http-request-view`. Open.
- `kira-ui` `FieldTable`: row height (web params row 20 px, GPUI about 33 px). Look `http-request-view`. Open.
- `kira-ui` radio control: the matrix environment activate is a 14 px radio on the web, a 22 px icon button here (`matrix-activate-*`). Open.
- `kira-ui` or shell: request views lack the web's run-state dash between Send and the tool buttons (`run-state`). Open.

## L1 data

- `kira-ui`: add the engine brand icons the web's `EngineIcon` draws; the tree and the view heads show a generic glyph.
- `kira-ui` toggle group: inner buttons keep their corner radius inside a joined outline group (`page-size-*`, `keyvalue-page-size-*`).
- `kira-ui`: toolbar icons draw at 12px; the web's at 13px.
- `kira-ui` `action_button`: a disabled button reports opacity 1 in the dump, the web 0.5 (`pager-*`, `toolbar-stop`).
- `kira-ui` `form_input`: no text alignment; the web centres the pager's page number.
- L1 open, own crates: query box ligature draws `<=` as one glyph and leaves the value uncoloured, Clear has no icon
  (`data-grid-filtered`); document tree rows 1.5px shorter and 2px left; connection privacy tab radius and texts
  (`connection-privacy-*`); key-value row margin and browse toolbar run-state dash. About 5900 compared values of 25
  L1 states still differ, many from shell and `kira-ui` causes above; see `report.md` after
  `bun apps/kira-space-gpui/specs/look/compare.ts`.
- L1 not L1's: 4 `colour-band` look failures (approvals dialog header, proof `ade-task-band`, git `repo-row`,
  automations `script-s-a`); `ade-agent-settings` and `ade-agents-tab` UI specs fail with no mock for
  `kira:agentport:list`.

## L5 operations and special windows

- `kira-ui` `panel`, `Card` section titles, `SectionHeading`: draw uppercase as the web's (mark keeps the text). Looks `docker-module*`, `automations-panel*`, `operations*`. Open.
- `kira-ui` `key_value_list`: data font for values. Look `docker-module--docker-container`. Open.
- `kira-ui` `virtual_list`: per-row height; web group rows are single height, container rows double. Look `docker-module*`. Open.
- `kira-ui` `log_lines`: borderless, elevated-fill variant; toggle group bordered (see L4 `segmented`). Look `docker-module--docker-logs`. Open.
- `kira-ui` `form_checkbox`: label draws larger than `text-kira-sm` since rem is 16px. Look `docker-module--docker-container`. Open.
- `kira-ui` tab strip: a scroll thumb shows under the Docker view tabs; the web hides it. Look `docker-module--docker-images`. Open.
- `kira-ui`: a module start view as the web's `ModuleStart` (large title at the top); `empty_state` is centred and small. Look `automations-panel--runs-panel`. Open.
- `kira-markdown` renderer (`gpui-base` text table): tables take the content width, as the web's; they fill the width now. Look `proof-window--proof-markdown-table-bar`. Open.
- `kira-shell` operations dock: data font for op rows and detail, segmented filter border, header cells marked. Looks `operations--*`, `colour-band--operations-connection-chips`. Open.
- `kira-core` restore dialog: row text size and family, toggle radius, icons. Looks `docker-restore*`, `automations-module--runs-restore-dialog`. Open.
- `kira-data` proof window: header, step tabs, shot buttons, console grid and editor font; no `ade-task-band` (fails `colour-band` "proof: window title band"). Looks `proof-window*`. Open.
- shell approvals and `kira-git`: `colour-band` "approvals: header band and target chip" (`dialog-header` not visible) and "git: repo and worktree rows, repo tabs" (`repo-row` not found) fail on GPUI. Open.
