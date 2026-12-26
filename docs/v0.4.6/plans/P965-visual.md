# P965 visual parity: fix list

Judged by eye from side-by-side pictures, web left, GPUI right. Rule: P965 Part 1 row in `SPEC.md`.

## Source

- Pictured commit: `29119aaa61`.
- Later commits are not pictured.
- Pictures: `/tmp/claude-0/s/333392028391/scratchpad/parity/<name>.png`. 152 pairs, not committed.
  Names starting `band-` come from the colour-band spec.
- Redo: `KIRA_LOOK=<dir> KIRA_LOOK_PICTURES=1` for both runs, then `compare.ts --pictures`
  (`plans/look-compare-triage.md`).
- "Likely" causes are not verified unless marked "Cause".

The owner may strike items.

## Ignored everywhere

1 to 2 px shifts, platform modifier labels, scrollbars and overview ruler, number input spinners,
carets and cursor-line marks, masked countdowns (magenta on web side), engine text wrapping.

## Screens with Fix-if-cheap items

- Settings panes (shared layout, `kira-shell/src/settings`): rows tighter than web. Appearance
  about 4 to 5 px below the table (`settings-appearance.png`). CLI tools about 5 px in total
  (`settings-cli-tools.png`). File types about 6 px in total (`settings-file-types.png`). About:
  GitHub row about 5 px lower, wider gap before external icon (`settings-about.png`).
- Approvals toast: module button shows a focus ring; empty state about 4 to 5 px higher
  (`approvals-toast.png`).
- Document editor: GPUI rings the editing row's header (`document-editor.png`).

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
