# P965 visual parity: fix list

Judged by eye from side-by-side pictures, web left, GPUI right. Rule: P965 Part 1 row in `SPEC.md`.

## Source

- Pictured commit: `29119aaa61`.
- Later commits are not pictured. `ef053318c9` and `9cbcbe437b` touch branch pickers, key/value
  toolbar, tabs and worktree dialog. Recheck items 5 and 7 and the refs popover before fixing.
- Pictures: `/tmp/claude-0/s/333392028391/scratchpad/parity/<name>.png`. 152 pairs, not committed.
  Names starting `band-` come from the colour-band spec.
- Redo: `KIRA_LOOK=<dir> KIRA_LOOK_PICTURES=1` for both runs, then `compare.ts --pictures`
  (`plans/look-compare-triage.md`).
- "Likely" causes are not verified unless marked "Cause".

The owner may strike items.

## Ignored everywhere

1 to 2 px shifts, platform modifier labels, scrollbars and overview ruler, number input spinners,
carets and cursor-line marks, masked countdowns (magenta on web side), engine text wrapping.

## Screens with Fix items, worst first

### ADE review diff

Fix:

1. `review-diff-gutter.png`. Comment thread uses mono font (web: sans). Thread "Close" and "Delete"
   are cut at the right edge. Left pane lacks the hatched filler opposite the thread. Hidden-lines
   rows differ: GPUI one full-width bar "95 hidden lines", web one row per side with chevrons.
   Selected file row has no outline. Likely `kira-review/src/review/thread.rs`,
   `review/layer.rs`, `kira-editor`.

### Git and Automations with nothing open

Fix:

2. `operations-list.png`, `runs-panel.png`, also behind most dialogs (`confirm.png`,
   `run-dialog.png`). "No repository open" and "No terminal open" sit mid-pane. Web puts them near
   the top. Cause: `kira-git/src/start.rs` and `kira-ops/src/automations/start.rs` pass
   `fill(true)` to `module_start`, and `EmptyState` in `kira-ui/src/controls/surface.rs` always
   centres. `kira-connect` does not fill and matches. `kira-api/src/start.rs` also fills; no
   picture of it.

Fix if cheap:

- `runs-panel.png`. "RUNNING 0" count sits beside its label; web right-aligns it.

### ADE sessions menu

Fix:

3. `ade-sessions-menu.png`. Filter is a bordered input without search icon; web is a borderless
   row with one. Session tabs have no gap or padding, run together and do not truncate names.
   "Sessions 6" trigger has no button background. "Stopped 2" header is much smaller and muted.
   Likely `kira-ade/src/sessions.rs` (`strip`), `kira-ade/src/sessions_menu.rs`.

### ADE plan

Fix:

4. `plan-branch-tip.png`. Branch hover card opens above and left, covering the plan list; web opens
   below the row, offset right. "Base changed from develop to main" lacks branch chips. Header
   branch chip and Base "main" chip are blue or grey; web amber. `plan-branch-plain-tip.png`:
   "Review code" tooltip lacks the ⇧⌘R kbd and both branch chips. Likely `kira-ade/src/plan/`.

### ADE links

Fix:

5. `links-wide-details-10pr.png`. Web puts the two PR cards side by side, Tickets under column 2.
   GPUI stacks the PR cards in column 1 and Tickets take column 2, so later groups move.
   Likely `kira-ade/src/links.rs`.
6. `ade-links-card.png`. PR popover overlaps the card and sits right; web opens below, left
   aligned. GPUI popover is wider and shows the full URL; web truncates. Card loses its highlighted
   border while the popover is open. Likely `kira-ade/src/links.rs`.

### Redis key

Fix:

7. `redis-string-edit.png`. "Edit value": web single-line input, focused, text selected. GPUI
   borderless multiline area, not focused or selected. Popover sits higher and offset, over toolbar
   icons. Likely `kira-data/src/keyvalue.rs` and `keyvalue/`.

### Approvals: database exemption

Fix:

8. `db-exemption.png`, `db-exemption-details.png`. SQL formatting differs: GPUI puts `/* big */` on
   its own line; web keeps `notes /* big */`. Likely `kira-studio/src/sql/format.rs`.

### ADE repos page

Fix:

9. `ade-repos-page.png`. "Source" value is mono (web sans). "Other settings" icon differs (web
   file, GPUI copy-like). Selected repo row `web-app` has no outline. Header band starts about 6 px
   lower, vertical rhythm differs, "BRANCHES" heading shows at the bottom in GPUI. Likely
   `kira-ade/src/repos.rs`.

### Console completion

Fix:

10. `console-completion.png`. Match highlight is blue; web bold pale yellow. Popup about 4 px
    lower. Likely `kira-editor`.

### S3 upload dialog

Fix:

11. `s3-upload-dialog.png`. Upload button has a shortcut kbd; web has none. Dialog about 5 px
    lower. Likely `kira-data/src/objects.rs` footer and the shared submit footer.

## Screens with Fix-if-cheap items only

- Data grid (`kira-grid`): selected cell has outline and fill, web fill only
  (`data-grid-cell-editor.png`, `data-grid-staged.png`, `proof-table-step.png`).
- Refs popover (`kira-ui` picker popover): about 8 to 12 px more inner padding, wider
  (`git-refs-popover.png`, `git-worktree-refusal.png`). Pictured before `ef053318c9`.
- Settings panes (shared layout, `kira-shell/src/settings`): rows tighter than web. Appearance
  about 4 to 5 px below the table (`settings-appearance.png`). CLI tools code rows 3 to 4 px each,
  about 13 px in total (`settings-cli-tools.png`). File types about 6 px in total
  (`settings-file-types.png`). About: GitHub row about 5 px lower, wider gap before external icon
  (`settings-about.png`).
- ADE task panel: SESSIONS section about 5 to 6 px tighter around the session row
  (`agent-usage.png`, `agent-usage-left.png`). ADE spacing work may already cover it.
- Approvals toast: module button shows a focus ring; empty state about 4 to 5 px higher
  (`approvals-toast.png`).
- Document editor: web shows an "Edit" hover tooltip, GPUI none; GPUI editing header has a border
  (`document-editor.png`).
- Restore dialogs: web hover-highlights "Not restored (2)", GPUI does not
  (`runs-restore-dialog.png`, `docker-restore-dialog.png`).

## No difference worth fixing

ADE links strip, related and sections wide; `links-wide-details`; plan branches pending, review and
stacked; day bars; weekend band; uncommitted review; task tints; gRPC; HTTP responses and request;
remaining approvals and exec review; task create; worktree prepare; run dialog; browse; connection
dialog and privacy; console error, find, explain; data grid layout; definitions; Docker; document
view; force push; git compare, inline diff, blame, graph, detail, row menu, stash, repo settings;
operations; proofs; schema dialog; other settings pictures; palette; restore offer; terminal; toast;
update dialog; menus and tooltips; status bar; stream view; variables; files window; Studio tree,
data head and tabs.

## Unverified, not counted

- ADE plan list scroll position differs after hover or click in several states. Likely the spec's
  scroll step.
- `git-diff-split.png`: web shows no add/remove highlight, GPUI does. Inline and compare match.
  Likely web was captured before Monaco computed the diff.
- `exec-rules-kubectl.png`: web is scrolled further and shows "Refresh". Presence in GPUI unknown.
- `band-studio-tabs-multi-selected.png`, `band-studio-tree-hover.png`: harness artefact. The spec's
  Control-click is a plain click on web (mac mock) and multi-select on GPUI. Web multi-selected tab
  colour is unpictured.

## Not pictured

No state in `specs/look/states.ts` or the colour-band spec targets these:

- ADE: task panel Activity and Sessions tabs, workflows, archived tasks, agent config, setup.
- Settings: Shared config, Capture, Mobile access, hosts, agent (Claude Code), Data, Cache, API,
  MCP, prompts (LLM) panes.
- Capture window.
- API start page, Docker volumes, networks, exec and unavailable states.
- Git empty repository and unusable-git panels.
- Web multi-selected Studio tabs (see above).

Gallery pages are excluded by rule.
