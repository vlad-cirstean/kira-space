# P965 Part 2: audit of the three share goals

Read at `bf0bd42565` on `chapter/v0.4.6`. Paths are under `apps/kira-space-gpui/crates/`, and per
crate omit `kira-<crate>/src/`.

**In flux:** kira-ade, kira-data, kira-ops and kira-git are being converted now. Their numbers and
lines age fast; count again before acting.

Method: source reading, `gpuiShare.ts`, `gpuiStyle.ts`, dedup `ratchet.ts`, plus throwaway scans. No
build, test or running app. Scans are regex, so hand-found lists can miss sites. Lists marked
"guard" come from a committed check.

## Verdict

| Goal | Met | Measured |
| --- | --- | --- |
| 1. 90 % of looks shared | Overall yes; not in ade or api | Counter 92.3 %; about 91.4 % corrected |
| 2. No typed sizes or colours in screens | No | Raw colours 0; 40 typed sizes the guard sees, about 70 lines more it does not |
| 3. Lists, dialogs, forms from shared blocks, checks reject hand-built | No | Blocks exist and most screens use them; 100 guard hits remain tree-wide, baselines allow 57 more |

## Goal 1: shared looks

Counter: 2,647 shared, 822 layout, 222 own. Look share is shared / (shared + own).

| Crate | Shared | Own | Counter % | Without phantom % |
| --- | --- | --- | --- | --- |
| app | | 0 | 100 | 100 |
| ade (in flux) | 488 | 87 | 84.9 | 83.9 |
| api | 321 | 36 | 89.9 | 89.2 |
| connect | 280 | 20 | 93.3 | 93.3 |
| data (in flux) | 322 | 19 | 94.4 | 94.3 |
| git (in flux) | 319 | 14 | 95.8 | 95.7 |
| ops (in flux) | 387 | 15 | 96.3 | 96.0 |
| review-window | 83 | 2 | 97.6 | 97.6 |
| shell | 441 | 29 | 93.8 | 93.8 |
| All | 2,647 | 222 | 92.3 | 92.0 |

To reach 90 %: ade own must fall from 87 to about 50. api needs about 4 fewer.

### Where the counter flatters

- **Phantom reuse, 104 calls.** `error_text` is matched by bare name. These calls are
  `kira_query::error::error_text` (`kira-query/src/error.rs:6`), which returns a `String`. The kira-ui
  element of that name is `kira-ui/src/forms/input.rs:1042`. `isLocal` in `gpuiShare.ts` accepts any
  `kira_` import. Corrected: 92.0 %.
- **Restyle through a variable, 16 sites.** Look set on a `let` in a later statement is not counted as
  own. With both fixes: about 91.4 %. Sites (creation line, restyle line):
  - ade `activity/steps.rs:293` (299), `links.rs:818` (823), `links.rs:1149` (1150),
    `plan/row.rs:899` (908), `repos.rs:701` (719)
  - api `request/chrome.rs:271` (280), `row.rs:146` (151)
  - connect `mcp_settings/exec.rs:547` (569)
  - data `grid/preview.rs:297` (311), `proof/mod.rs:348` (381)
  - git `chrome.rs:155` (198), `repo_rows.rs:152` (157), `repo_rows.rs:208` (219)
  - shell `approvals/card.rs:114` (116), `approvals/response.rs:231` (233),
    `operations/detail.rs:164` (181)
- **kira-review and kira-core views are not screens to the counter.** kira-review alone: 83.3 %.
  kira-core views alone: 70.6 % (60 shared, 25 own). All included: 91.2 %.
- **Sites weigh the same.** One `text(..)` offsets one fully hand-styled row.
- **Single-use definitions.** About 45 shared names have one use in one screen: look moved, not reused.
- **Local helpers** with own look count once, however many callers.
- Checked and harmless: behaviour-only wrappers (`guarded`, `submits`, `mark`-like helpers). Without
  them the counter still reads 92.2 %.

No check enforces 90 %. Baselines only stop growth, and are stale: `own/kira-api` allows 269 per
thousand (now 101), `own/kira-connect` 148 (now 67), `own/kira-shell` 70 (now 62).

### Own-look sites (222, guard)

- **ade** (in flux): `activity.rs:298,996`; `activity/audit.rs:113`; `activity/proof.rs:217,287`;
  `activity/steps.rs:201,217,267`; `agents.rs:324,508`; `approvals.rs:260,270`; `archived.rs:183,210`;
  `automations.rs:94,152,211`; `forward.rs:184,198`; `host_ops.rs:86`;
  `links.rs:720,802,872,883,908,1034,1053`; `panel.rs:367,467,502,516`; `plan.rs:924,973,1086,1094`;
  `plan/add_link.rs:257`; `plan/branches.rs:256`; `plan/card.rs:58,136,182,226`;
  `plan/day.rs:58,107,112,124,135`; `plan/drag.rs:43,267`; `plan/family.rs:115,136,205,221`;
  `plan/fold.rs:41`; `plan/jump.rs:150`; `plan/later.rs:209,369`; `plan/pr_tip.rs:131,147`;
  `plan/row.rs:518,710,771,863,881,997`; `plan/said.rs:110,157,176`; `plan/shell.rs:174,247`;
  `plan/status.rs:76`; `plan/tip.rs:165,170,427`; `repos.rs:496,518`;
  `sessions.rs:113,115,134,139,404,504`; `sessions_menu.rs:534,538,547,578`; `workflows.rs:416,433`
- **api**: `environments/cells.rs:293,434`; `environments/history.rs:130`;
  `environments/table.rs:60,784,875,1098`; `environments/view.rs:729,745,799`;
  `grpc/history.rs:158,171`; `grpc/pane.rs:192`; `grpc/response.rs:285,361`;
  `http/compare.rs:201,206,255,270,292,361`; `http/history.rs:257,277`; `http/pane.rs:82,247`;
  `http/raw.rs:209`; `http/response.rs:523`; `request/chrome.rs:499`;
  `request/popover.rs:360,495,532,575,608,653`; `row.rs:51,84`
- **connect**: `datagrip.rs:304`; `engines.rs:84`; `filters_dialog.rs:571`; `mask_review.rs:615`;
  `mcp_settings/exec.rs:240`; `mcp_tab.rs:436`; `panel.rs:245`; `paste_panel.rs:236,263,276,384`;
  `privacy_tab.rs:221,226,307,491,529,607`; `row.rs:125`; `start.rs:97,117`
- **data** (in flux): `browse/list.rs:62,129`; `console/schema_dialog.rs:337`;
  `console/view/results.rs:157`; `definition/sections.rs:107`; `doc_list.rs:442,567,596,637`;
  `keyvalue/rows.rs:48,68,89`; `proof/mod.rs:455,470`; `proof/step.rs:511,706`;
  `stream/rows.rs:98,119,147`
- **git** (in flux): `badges.rs:183`; `columns.rs:144,170`; `list.rs:245,281,288,390`;
  `refs_popover.rs:424,443,885`; `repo_list.rs:985`; `review_commits.rs:524,581`; `toolbar.rs:529`
- **ops** (in flux): `automations/file_tabs.rs:43`; `automations/outcome.rs:199`;
  `automations/params.rs:325`; `automations/side.rs:1246`; `automations/strip.rs:82,88`;
  `docker/common.rs:177,271,405`; `docker/detail.rs:478`; `docker/logs.rs:381`;
  `docker/panel.rs:241,750`; `docker/view.rs:83`; `repo_file/form.rs:663`
- **review-window**: `files/pane.rs:700`; `review/panes.rs:66`
- **shell**: `agent_usage.rs:353`; `approvals/card.rs:129,267,280`; `approvals/exec_card.rs:114,178,309`;
  `approvals/kinds.rs:2045,2945,2966,2996,3023,3066,3134,3294`; `approvals/request_line.rs:215,266`;
  `capture_window.rs:269,320`; `config_sync/toast.rs:105`; `operations/detail.rs:229,432,494,686`;
  `settings/appearance.rs:277,321`; `settings/llm.rs:571`; `window.rs:289,305`

## Goal 2: typed sizes and colours

No raw `rgb`, `hsla` or hex colour in any screen. Typed transparency remains (marked alpha).

### Seen by `gpuiStyle.ts` (40)

- **api** 16: `environments/dialog.rs:710,723`; `environments/table.rs:41,42`;
  `environments/view.rs:49,529`; `grpc/response.rs:43`; `grpc/schema.rs:469`; `http/compare.rs:333`;
  `http/history.rs:257`; `http/raw.rs:182`; `request/popover.rs:446,492,496`; `row.rs:29,57`
- **connect** 5: `datagrip.rs:342`; `file_form.rs:873`; `panel.rs:393`; `paste_panel.rs:303`;
  `start.rs:173`
- **git** (in flux) 14: `badges.rs:54,109,187`; `detail_pane.rs:536,538`; `prompts.rs:36`;
  `refs_popover.rs:564`; `repo_rows.rs:172` (two); `repo_settings.rs:265`; `review_commits.rs:46`;
  `review_files_pane.rs:286`; `toolbar.rs:141,532`
- **review-window** 5: `review/mod.rs:53`; `review/panes.rs:85`; `review/removed.rs:140,198`;
  `review/submit.rs:329`
- ade, app, data, ops, shell: 0

### Not seen by the guard

The number passes through a constant, function argument, array, match arm, `f64`, `.range(..)`,
`.icon_size(..)` or `spinner(..)`. A guard zero for ade, data, ops and shell is not a real zero.

- **ade** (in flux): `plan/day.rs:49` (alpha 0.35, 0.18), `:105` (alpha 0.5)
- **api**: `request/chrome.rs:45,46` (pane 260, 120 to 800); `row.rs:203` (alpha 0.5)
- **data** (in flux): `browse.rs:62,615`; `celleditor.rs:37,38`; `celleditor/view.rs:496`;
  `console/view/keyvalue.rs:21`; `definition/sections.rs:45,46,48,49,50,51`; `doc_list.rs:44`;
  `keyvalue/rows.rs:24`; `proof/mod.rs:268`; `proof/step.rs:51,52`; `stream/rows.rs:35,37`
- **git** (in flux): `columns.rs:17,18`; `list.rs:34,35,55,56`; `review_comments_pane.rs:64`;
  `review_commits.rs:49`; `toolbar.rs:531`; `view.rs:174,175,177`
- **ops** (in flux): `automations/side.rs:1266`; `docker/common.rs:188` (alpha 0.15);
  `docker/overview.rs:487`; `docker/panel.rs:781`
- **review-window**: `files/pane.rs:59,60`; `review/panes.rs:19,20,22,26,27`
- **shell**: `approvals/card.rs:37` (alpha 0.5); `approvals/kinds.rs:939` (alpha 0.2),
  `:2610-2614`, `:2841`; `approvals/panels.rs:25,27`; `operations/tree.rs:88-90,107-113`;
  `settings/appearance.rs:40`; `settings/llm.rs:877`

Shared owners keep typed sizes by design (kira-core 19, kira-terminal 15); kira-review 0.

## Goal 3: shared blocks and checks that reject

Blocks exist: `list_row`, `pressable`, `row_menu`, `roving`, `virtual_list`, `query_state`,
`error_alert`, `ask`, `framed`, `guarded`, `submits`, `SubmitFooter`, `SaveFooter`, `field`, `form_*`.

Dedup families, hits now / baseline: bar 3/3, card 3/4, confirm 5/11, error-alert 12/34,
hand-press 30/43, list-keys 1/2, query-state 9/14, quiet-text 0/2, row-menu 8/10, submit-chord 4/6,
table-head 2/2, tool-button 23/26. **100 hits remain tree-wide (library-tooltip adds 2 more); 57 new hand-built
copies could land green.** Nine of the 100 sit in
kira-ui, kira-terminal, kira-editor and kira-testhost, not listed below.

### Lists

- `list_row` has 11 uses in screens. **ade, git and review-window have none.**
- Rows styled by hand over `pressable` (keys work, look and row behaviour are copied; no guard):
  - ade (in flux) `activity/proof.rs:217`, `plan.rs:924,973`, `plan/branches.rs:256`,
    `plan/day.rs:185`, `plan/family.rs:136,205`, `plan/fold.rs:41`
  - api `request/popover.rs:608`
  - connect `engines.rs:84`, `start.rs:97`
  - data (in flux) `console/view/results.rs:149`, `definition/sections.rs:280`, `grid/preview.rs:297`,
    `proof/step.rs:511`
  - git (in flux) `local_pane.rs:245`, `refs_popover.rs:443`
  - ops (in flux) `automations/live.rs:105`
  - shell `approvals/kinds.rs:3192`, `config_sync/review.rs:201`, `operations/detail.rs:229`
- hand-press (guard):
  - ade `automations.rs:103,172`, `forward.rs:187`, `links.rs:918,1045`, `plan/card.rs:192,233`,
    `plan/family.rs:65,230`, `plan/later.rs:238`, `plan/row.rs:529,1004`, `plan/shell.rs:263`,
    `workflows.rs:450`
  - api `environments/cells.rs:305`; connect `row.rs:135`; core `view/swatch.rs:56`
  - data `doc_list.rs:466`, `stream/rows.rs:213`
  - git `list.rs:298`, `review_commits.rs:531`, `search_box.rs:456`
  - ops `automations/side.rs:1385` (harmless: only stops propagation)
  - shell `approvals/kinds.rs:2960,3151` (harmless: resize grips)
- **Likely mouse-only, by source:** ade `workflows.rs:450` (list row, no focus or role), git
  `review_commits.rs:531` (header, no focus), connect `row.rs:135` (Role::Button, no focus or keys).
- Own list keys: data `doc_list.rs:397` (guard). Missed by guard: ade `links.rs:381-393`, git
  `search_box.rs:223-242`. Accepted exceptions: git `view.rs:1363` (graph), api
  `environments/table.rs:747` (matrix).
- row-menu (guard): ade `links.rs:926`, `panel.rs:542`, `sessions.rs:368`; core
  `view/tree_panel.rs:223`; git `list.rs:299,346`; ops `automations/side.rs:1506`.
- table-head (guard): data `keyvalue/rows.rs:93`, `stream/rows.rs:102`. bar: data
  `grid/tools.rs:319,580`; git `chrome.rs:157`.
- tool-button (guard): core `view/tree_panel.rs:290`; ade `plan/add.rs:734`, `plan/branches.rs:700`,
  `plan/later.rs:159`; review `diff_view.rs:404,419`; data `browse.rs:417`, `console/view.rs:533`,
  `definition.rs:345`, `documents.rs:484`, `documents/tools.rs:339`, `grid/tools.rs:547`,
  `pager.rs:170`; git `refs_popover.rs:408,921`, `repo_list.rs:476`, `review_commits.rs:256`,
  `toolbar.rs:104`; ops `automations/side.rs:1192`; shell `approvals/exec_card.rs:176,540`,
  `config_sync/toast.rs:70`, `settings/hosts.rs:309`.
- library-tooltip: ade `plan/pr_tip.rs:129`, `plan/tip.rs:478`.

### Loading, empty and error states

- query-state (guard): data `proof/step.rs:201`; git `repo_list.rs:592`, `review.rs:809`,
  `review_commits.rs:280`, `view.rs:798,1462,1742`; ops `docker/unavailable.rs:23`; review
  `diff_view.rs:474`.
- error-alert (guard): ade `activity.rs:806,1010`, `archived.rs:124,201`, `forward.rs:124`,
  `panel.rs:557,614`, `port.rs:961`, `setup.rs:209`; core `restore/dialog.rs:162`,
  `view/config_secrets.rs:369,417`.
- Same shape, missed by guard: ade `agents.rs:368`, `forward.rs:128`; ops `config_pane.rs:271,295`.
- Error line built as `toned(Tone::Error, ..)`: about 45 screen sites, no guard. Some are legitimate
  coloured words, so each needs a look before a rule counts them.

### Dialogs

- Every dialog found uses the kira-ui frame; no hand-drawn modal.
- confirm (guard, all ade): `activity/proof.rs:149`, `confirm.rs:61`, `ops.rs:247`, `port.rs:363`,
  `repos.rs:206`.
- Raw `dialog(..)` instead of `framed` (9): ade `launch.rs:523`, `port.rs:397`; data
  `console/schema_dialog.rs:319`, `objects.rs:305`; ops `automations/confirm.rs:446`,
  `automations/file_dialog.rs:519`, `automations/run_dialog.rs:430`, `automations/target.rs:144`,
  `docker/host.rs:159`.
- `SubmitFooter` or `SaveFooter` in four screen dialogs only: api `environments/dialog.rs:973`, ops
  `automations/run_dialog.rs:442` and `automations/file_dialog.rs:537`, review-window
  `review/submit.rs:357`.
- Primary footer button built by hand:
  - ade `launch.rs:518`, `plan/ask.rs:505`, `port.rs:443`
  - api `http/dialogs.rs:511,694,951`, `http/edit_raw.rs:175`
  - connect `datagrip.rs:605`, `file_form.rs:357`, `filters_dialog.rs:581`, `masking_prompt.rs:106`,
    `mcp_settings/rule_dialog.rs:419`, `new_dialog.rs:250`
  - data `console/schema_dialog.rs:227`, `objects.rs:302`
  - git `force_push.rs:222`, `name_dialog.rs:327`, `prompts.rs:187`, `repo_settings.rs:429`,
    `stash_dialog.rs:120`, `worktree_dialog.rs:500`
  - ops `automations/target.rs:174`, `docker/host.rs:175`
  - shell `prompts/git_credential.rs:170`, `settings/hosts.rs:661`, `settings/mod.rs:481`
- `submits` used by three screen dialogs: connect `file_form.rs:115`, ops
  `automations/run_dialog.rs:450`, review-window `review/submit.rs:367`. Others wire submit themselves
  or lack it; not checked one by one in the running app.
- submit-chord (guard): ade `activity.rs:743`, `links.rs:891`; data `celleditor/view.rs:634`; review
  `review/thread.rs:306`.
- Discard prompt wired by hand instead of `guarded`: ade `plan/ask.rs:539`; data `objects.rs:315`.

### Forms

- Hand-built field (label, control, error): api `environments/dialog.rs:413`; connect
  `paste_panel.rs:303`.
- Raw library control: ade `plan/jump.rs:147` (`DatePicker`); connect `paste_panel.rs:252`
  (`Textarea`); data `grid/edit.rs:75` (`Textarea`, cell editor).
- Form controls and no `field(..)` in the file, to check: ade `launch.rs`, `port.rs`, `workflows.rs`;
  api `http/body.rs`; connect `paste_panel.rs`, `privacy_tab.rs`; data `keyvalue/edit.rs`,
  `objects.rs`, `stream/write.rs`; ops `automations/file_params.rs`, `automations/params.rs`,
  `automations/run_dialog.rs`; review-window `review/submit.rs`; shell `capture_window.rs`,
  `prompts/git_credential.rs`. Some are bare search or toolbar inputs, which is fine.

## Checks: landed

Missing checks 1 to 8 of this audit are in `gpuiShare.ts`, `gpuiStyle.ts` and `families.ts`. No
screen code changed. Numbers above are from before; the baselines hold the present ones.

- Screens for the share: `slice`, `app`, all of `kira-core`, `kira-review`. Total 90.7 %.
- `look/<crate>` replaces `own/<crate>`: own look per thousand, lower-only for every screen.
  `floor/<crate>`: per thousand under 90 %, only for the crates below it.
- New `gpuiStyle.ts` kinds: `override-let`, `colour`, `alpha`, `literal`.
- New families: `gpui-hand-row`, `gpui-raw-dialog`, `gpui-dialog-primary`, `gpui-raw-control`,
  `gpui-hand-field`, `gpui-form-submit`, `gpui-toned-error`, `gpui-list-key-arms`.
  `gpui-error-alert` now counts every `alert(AlertVariant::Error)`.

## Still open

- Below 90 %: kira-core 69.8 % (`floor` 202), ade 83.0 % (70), kira-review 83.9 % (61), api 88.7 %
  (13).
- `look` limits for ade, data, git and ops sit above the retired `own` ones (151, 55, 43, 30 then;
  170, 62, 52, 32 now). The counter sees more; no screen changed.
- Every new kind and family starts at today's count, so existing copies stay until converted.
- `literal` has no per-site reason list. It counts non-size numbers too (byte caps, thresholds), and
  skips integers and the factors 1, 100, 1000, 1024, 60000 beside an operator. Its limit reaches 0
  only with a reasoned exception list.
- Source heuristics, not proofs: `gpui-form-submit` reads a whole file, not one dialog;
  `gpui-hand-field` finds only the two shapes this audit found; `gpui-toned-error` counts coloured
  words as well as messages; the `let` follow sees method chains on the name, not a value passed on.
- Item 9: a family rejects hand-built forms only once its limit is 0, with named exceptions for
  grips, graph and matrix. None is named yet.

## Suggested order

1. api and connect sizes, then api own looks: outside the crates in flux.
2. Shared dialog footer sweep, then `list_row` in ade and git after their conversions land.
3. kira-core views, ade, kira-review and api to 90 %.
