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

## Second pass

Read at `3ac3ac1b4a` on `chapter/v0.4.6`. Sources were read at `fd0e39b334`; four small commits
landed since. Share counter, style check and family scan rerun on the new tip give the same numbers.
Same method: source, committed checks, throwaway scans. No build, test or running app.

Not landed, so not counted: `stream/p965-listrow` (ade Later shelf row, pending user decision) and
`stream/p965-parity` (web and GPUI visual differences). Later shelf row counts as hand-built below.

### Verdict

| Goal | Met | Measured |
| --- | --- | --- |
| (a) 90 % of looks shared, per crate | Yes for app and every slice; no for kira-core and kira-review | Counter 93.5 %, corrected 92.5 %. Lowest slice ade 90.8 %, corrected 90.2 %. kira-core 69.8 %, kira-review 83.9 % |
| (b) No typed sizes or colours in screens | Nearly | Raw colours 0. 3 typed sizes in slices, 4 typed font weights, 4 typed sizes in kira-core |
| (c) Lists, dialogs, forms from shared blocks | Dialog frame yes; rest no | No hand-drawn modal, no hand confirm. 114 guard hits, 16 hand-built rows, 9 form dialogs without `submits` |
| Mouse-only controls | No | 4 without any keyboard path, 4 more partly |

### (a) Look share

Counter: 2,768 shared, 824 layout, 191 own (first pass: 222 own, over fewer crates).

| Crate | Shared | Own | Counter % | Corrected % |
| --- | --- | --- | --- | --- |
| app | 6 | 0 | 100 | 100 |
| ade | 506 | 51 | 90.8 | 90.2 |
| api | 332 | 13 | 96.2 | 94.1 |
| connect | 284 | 12 | 95.9 | 95.9 |
| data | 338 | 18 | 94.9 | 92.8 |
| git | 316 | 16 | 95.2 | 94.0 |
| ops | 358 | 12 | 96.8 | 95.2 |
| review-window | 86 | 2 | 97.7 | 97.7 |
| shell | 430 | 31 | 93.3 | 92.5 |
| kira-review | 52 | 10 | 83.9 | 83.9 |
| kira-core | 60 | 26 | 69.8 | 69.8 |
| All | 2,768 | 191 | 93.5 | 92.5 |

ade passes by under one point: 6 more own sites put the counter below 90 %, 2 more the corrected
figure. ade-task has no look calls.

To reach 90 %: kira-core own must fall from 26 to 6, kira-review from 10 to 5.

- **kira-core own**: `restore/dialog.rs:211,267,295,303,309,319,335,348,394,439,452`;
  `view/agent_start.rs:248,276,315`; `view/approval.rs:38`; `view/config_secrets.rs:357,393,404`;
  `view/run_state.rs:74`; `view/swatch.rs:34,42`; `view/task_bar.rs:94,102,114,159,182`.
- **kira-review own**: `file_view.rs:1006`; `review/thread.rs:345,351,361,484,558`;
  `tree.rs:267,304,308,322`.

Counter holes, all now in the corrected column:

- **`h_flex` and `v_flex` of `gpui_component`** count as local, not as library helpers. 100 calls in
  screens, 6 with own look: ops `docker/detail.rs:165,415`, `docker/exec.rs:233`,
  `docker/restore.rs:52`, `automations/preview.rs:208`, `automations/run_dialog.rs:440`.
- **Look on something the counter does not follow** (local function result, passed element, `self.x()`),
  about 19 sites: ade `sessions.rs:127,132,134`; api `environments/cells.rs:412,477,480`,
  `environments/table.rs:790,956,1124,1182`; data `keyvalue/rows.rs:109,124,128`, `paged.rs:553`,
  `proof/step.rs:752`, `stream/rows.rs:174,197,202`; git `search_box.rs:445`.
- **Surface setters missing from the look list** (`floating_surface`, `rule_*`, `section_head`):
  git `review_files_pane.rs:251`, `search_box.rs:607`; shell `config_sync/toast.rs:107`,
  `prompts/typing.rs:88`.
- **Closures counted as shared**: 68 calls (shell 23, git 20, api 13, ade 7, data 5), plus 5 names that
  do not resolve.

Not corrected, since they are judgement:

- 8 `RowLook { .. }` values count as shared although the screen picks the fills: ade
  `plan/card.rs:188`, `plan/row.rs:1002`, `links.rs:1001`; data `proof/step.rs:533`,
  `grid/preview.rs:309`, `console/view/results.rs:152`; git `local_pane.rs:252`; ops
  `automations/live.rs:99`.
- 53 shared names have one use in screens. Look moved there, not reused.

Limits are stale: `floor/kira-ade` still allows 59 and `look/kira-ade` 159 (now 92). ade can fall well
under 90 % and stay green.

### (b) Typed sizes and colours

Style check in slices and app: `px` 0, `step` 0, `const` 0, raw `colour` 0, `alpha` 0. Scan for
`rgb`, `hsla(`, `Hsla {`, typed `.alpha(` and `.opacity(` finds none. Typed alphas of the first
pass are gone.

Real sizes left:

- **Allowed by a limit**: data `doc_list.rs:41` (padding 8), `celleditor/view.rs:501` (7/12 of the
  width); git `badges.rs:187` (font minus 1).
- **Missed by the check**: integer font weights 400, 500, 700 at data `proof/shot/frame.rs:97,330` and
  `proof/shot/prose.rs:89,173`. This is the picture painter, which has no kira-ui element to call.
- **kira-core, which `literal` skips**: `restore/dialog.rs:273` (`spinner(13.0, ..)`; `SPINNER`
  exists), `layout.rs:25,28,37` (default panel sizes 260, 200, 180).

Looks picked in screens without a number, also not seen:

- `.rounded_full()`: ade `activity/steps.rs:210`, `sessions.rs:122,140`, `plan/day.rs:68`,
  `plan/row.rs:913`; core `view/swatch.rs:37`.
- `.h_px()`: ade `plan/day.rs:128`. `.border_dashed()`: ade `plan/drag.rs:271`.
- Bare `lengths::` tokens instead of the scale types: data about 41 (35 in `proof/shot`), core about
  33, git 5, shell 4. Tokens, not typed numbers.

22 of the `literal` limit are mostly byte caps, thresholds and tolerances. Only the data sites above
are sizes. Counts such as `line_clamp(2)`, `grid_cols(3)` and textarea rows are not sizes.

Caveat: numbers moved more than they merged. `kira-ui/src/scale.rs` held 140 constants at the first
pass and 236 at `fd0e39b334`. 196 of those are used by one file, 12 by none outside it. Goal is met by
location, not by a smaller scale. 420 px alone has five constants beside its two scale steps.

### (c) Shared blocks

Guard hits, tree-wide (limit in brackets where it is higher): bar 3, card 3, confirm 0, raw-dialog 0,
dialog-primary 0 (3), error-alert 0, quiet-text 0, raw-control 2 (examples), hand-field 1,
form-submit 11, hand-press 19 (21), hand-row 2 (4), list-key-arms 12, query-state 8, row-menu 6,
submit-chord 4, table-head 2, toned-error 24 (26), tool-button 17 (20). Total 114, plus
library-tooltip 2. New families were added after the first pass, so 100 then is not comparable.
Limits still let 12 new copies land.

**Lists.** `list_row` now has 23 calls in screens (11 before); only review-window has none.

Rows still built by hand over `pressable`:

- ade `plan.rs:965` (span row, own border and fill); `plan/later.rs:212` (pending user decision);
  `automations.rs:165` (run summary); `forward.rs:207` (`disclosure` fits; toggle has no role or name);
  `plan/branches.rs:257` (link button fits); `plan/day.rs:185` (label with a menu)
- git `refs_popover.rs:445`; shell `config_sync/review.rs:200`, `operations/detail.rs:229`

Over a plain `div`:

- ade `plan/shell.rs:247` (tab button; shared `tabs` exists)
- data `doc_list.rs:416`, `keyvalue/rows.rs:63`, `stream/rows.rs:197`. The last two draw their own head
  and columns too (table-head); need is a selectable, resizable table.
- git `search_box.rs:445`, `review_commits.rs:525,582`

Named exceptions: git `list.rs:293` (graph row), shell `approvals/kinds.rs:3184` (matrix). Neither is
named in a family yet.

List keys by hand where shared list keys (`overlay/nav.rs`) look like a fit: ade `links.rs:380`, git `search_box.rs:219`. Rest of the
family is reorder, matrix, graph, resize or no list at all (git-state `graph_stream.rs:138`, ops
`automations/preview.rs:134` are false hits).

**Loading and error states.** query-state: git `repo_list.rs:557`, `review.rs:763`,
`review_commits.rs:256`, `view.rs:774,1475,1713`; ops `docker/unavailable.rs:17`; review
`diff_view.rs:457`. git `view.rs:774` is an action's retry, not a read state.

**Dialogs.** Every one uses `framed`. No raw `dialog(..)`, scrim or modal layer in a screen.
Primary footer buttons use `primary_button`, `SubmitFooter` or `SaveFooter`.

- No `submits`, so no shared Mod+Enter, in a dialog with fields: ade `launch.rs:523`,
  `plan/ask.rs:529`, `port.rs:387`; data `objects.rs:305`; git `force_push.rs:210`,
  `name_dialog.rs:319`, `repo_settings.rs:417`, `stash_dialog.rs:111`, `worktree_dialog.rs:492`.
- Other two form-submit hits are fine: data `grid.rs` is no dialog, shell `prompts/git_credential.rs`
  answers through `chorded`.
- Discard question wired by hand: shell `prompts/git_credential.rs:148`, `settings/mod.rs:454`.
- submit-chord: ade `activity.rs:720`, `links.rs:927`; data `celleditor/view.rs:633`; review
  `review/thread.rs:301`. None is a dialog, so `submits` does not fit as it is.
- Floating cards built by hand: git `search_box.rs:607`; shell `config_sync/toast.rs:99`,
  `prompts/typing.rs:88`. Shared `toast` exists in kira-ui; not checked whether it takes a count and
  own buttons.

**Forms.** Raw library control: 0 in screens (3 before). hand-field: api `environments/dialog.rs:419`
is a false hit now; it wraps the shared `field`. Forms are built from shared controls.

### Mouse-only controls

First pass named three. connect `row.rs` and ade `workflows.rs` are fixed. git `review_commits.rs:539`
answers Enter through the list.

No keyboard path found:

- ade `plan/family.rs:68`: parent chip, `Role::Button`, no focus or keys. Used on card, panel and archived
  page.
- shell `operations/toolbar.rs:190`: module filter. Press sits on a wrapper's `on_mouse_down`; the button
  inside has no `on_press`, so Enter does nothing.
- data `stream/rows.rs:120`: column resize grip, drag only.
- shell `approvals/kinds.rs:2937`: column resize grip, drag and double click only. Row grip at 3126 and git
  `columns.rs:132` take keys, so a shared grip has a model.

Partly:

- ade `plan/row.rs:519`: PR glyph, `Role::Button`, no focus. Row menu copies the PR link, does not open
  it.
- data `stream/rows.rs:214`: a cell press picks the column; row keys do not.
- ade `panel.rs:541`: task menu on the panel head, right click only. Board card offers the same menu.
- editor `diff/marks.rs:154,190`: line marks and numbers, no focus. Keyboard route not verified.

Has another route: ade `links.rs:1117` (link title; Open button in same card), ade
`plan/card.rs:238` (double-click rename; menu has it), git `list.rs:293` (grid keys), data
`console/view/results.rs:190` (middle click closes; close button exists).

### Still to do, in order

1. Four mouse-only controls. One shared resize grip with keys covers two.
2. `submits` in the nine form dialogs, then `gpui-form-submit` to 0 with two named exceptions.
3. kira-core `restore/dialog.rs` and `view/task_bar.rs` (16 of 26 own sites), then kira-review
   `review/thread.rs` and `tree.rs`.
4. Lower the style and family limits. Drop `floor/kira-ade`.
5. Counter: treat `h_flex` and `v_flex` as library, skip closures, add surface setters. Style check: add
   integer weights, `rounded_full`, `h_px`, and `literal` for kira-core.
6. ade hand rows, git search options, data keyvalue and stream tables.

## Honest count

Read at `876911a484`. Four counter holes closed in a trial change, with one test each. **Not
committed:** each hole alone raises some `look/<crate>` past its limit in `gpui-style.json`, and no
limit is raised. `gpuiShare.ts` on the branch still has all four holes.

Share is shared / (shared + own).

| Crate | Committed counter, shared / own | % | Holes closed, shared / own | % | `look` now / limit |
| --- | --- | --- | --- | --- | --- |
| app | 6 / 0 | 100 | 6 / 0 | 100 | 0 / 0 |
| ade | 511 / 51 | 90.9 | 502 / 55 | 90.1 | 99 / 92 |
| api | 335 / 13 | 96.3 | 323 / 19 | 94.4 | 56 / 37 |
| connect | 287 / 12 | 96.0 | 287 / 13 | 95.7 | 43 / 40 |
| data | 344 / 15 | 95.8 | 343 / 28 | 92.5 | 75 / 42 |
| git | 321 / 14 | 95.8 | 304 / 16 | 95.0 | 50 / 46 |
| ops | 360 / 12 | 96.8 | 360 / 18 | 95.2 | 48 / 32 |
| review-window | 86 / 2 | 97.7 | 85 / 2 | 97.7 | 23 / 23 |
| shell | 432 / 31 | 93.3 | 417 / 33 | 92.7 | 73 / 67 |
| kira-review | 60 / 1 | 98.4 | 60 / 1 | 98.4 | 16 / 16 |
| kira-core | 82 / 0 | 100 | 81 / 0 | 100 | 0 / 0 |
| All | 2,824 / 151 | 94.9 | 2,768 / 185 | 93.7 | |

Every crate stays at 90 % or more. ade has no margin: one more own site puts it under.

Holes, and what each moves alone:

- `h_flex` and `v_flex` imported from `gpui_component` counted as local: ops +6 own.
- Calls of a local value (closure, `Fn` parameter) counted as shared: 56 calls (ade 9, api 12, core 1,
  data 1, git 17, review-window 1, shell 15). Second pass estimated 68 from a regex scan.
- `floating_surface`, `rule_*`, `section_head`, `framed`, `bold` not read as look: git +2, shell +2 own.
- Look on an element no counted call starts (local function result, passed element): one own site per
  chain, mostly in data and api.

Still not counted, so the figures stay upper bounds: `RowLook` fills picked by a screen, names used
once, `.medium()` on a passed element (same name as a `Cell` and badge variant), and setters on a
`self`, `cx` or `pen` receiver.

To land: bring ade, api, connect, data, git, ops and shell back under their `look` limits in Rust,
then apply the trial change.
