# P962 red batch (H3)

State: open. Tree `8bbea8a51c`, Linux, quiet box, one thing at a time under `build-gate.sh`. No product code changed.

Owners: **main** = ADE, studio, other shell; **helper** = ops, proof, shell, review; **wire** = the rest.

| H3 item | Result |
|---|---|
| 1 build test host, app, sidecar | done |
| 2 tier A and pending: GPUI suite | 2,528 run: 2,430 passed, 98 failed (96 listed pending, 2 unlisted) |
| 2 unit tests of workspace crates | 1 failing test (`kira-gallery`) |
| 3 tier B look compare | ran; 16,440 values differ |
| 4 web driver, changed locked specs | 205 specs, 1,520 tests: 1,505 passed, 15 failed |
| 5 close flush | passed for request and repository file; see below for cell edit and note |
| 6 speed | within limits (diff re-measured); 2 subjects not run |
| 7 pending reasons | not run here: owned by other sessions |

## Unlisted GPUI failures (wire)

`widgets/controls.spec.ts`: `keys, spinners, progress bars and skeletons are drawn` (spinner 3, expected 2) and
`cards carry their variant` (card 6, expected 3). Likely cause, not confirmed: `dff5098bd1` added gallery entries and the
spec counts stayed.

State: fixed. The counts were updated after the red tree; `widgets/` passes 100 of 100 on GPUI.

## Unit tests

`cargo test --workspace --no-fail-fast`: 471 passed, 3 failed.

- wire: `kira-gallery` `every_public_widget_has_a_gallery_entry`: `controls::module_start`, `forms::pick_select` have none.
  State: fixed, `cargo test -p kira-gallery` passes.
- Not a failure: 2 `kira-wire` `contract` tests need `--features kira-wire/strict`; with it, `kira-wire` passes.

## GPUI pending failures (96)

All 96 listed keys still fail; none passes, so `gpui-pending.json` is unchanged. Numbers are spec line numbers. Cause is
read from the first failing step, not debugged.

| Owner | Crate or area | Cause | Tests | Specs |
|---|---|---|---|---|
| main | `kira-ade` repos.rs | Repository settings form and config pane not built (`repo-file` absent) | 29 | `ade-repos` 51,82,150, `ade-v2-repo-script` 89, `config-sync-repos` 116, `repo-config-file` 54,84,105,115,125,136,155,162, `repo-config-form` 51,69,81,96,104,116,131, `repo-script-picker` 71,87,97,123,135,162,179, `repo-services` 111,121 |
| main | behaviour | Element, state or value missing or different (first failing step) | 16 | `ade-v2-card-icons` 113, `ade-v2-notes` 67, `modules` 94, `studio/api-ui-consistency` 1087, `studio/http-request-body` 35,123, `studio/mcp-prepare` 41,56,87, `studio/studio-mcp-copy` 21, `studio/tab-multi-select` 86, `studio/tab-window-move` 161, `studio/tooltips` 75,301, `studio/tree` 134, `ui-leftovers` 601 |
| main | UI harness | Spec reads a DOM attribute, class, CSS property or option GPUI marks lack | 10 | `ade-v2-archived` 89, `ade-v2-last-said` 129, `ade-v2-links-strip` 261, `ade-v2-notes` 171,210, `ade-v2-proof-chain` 157, `ade-v2-task-files-window` 22,218,230, `ade-v2-task-title-line` 61 |
| main | `kira-ade` activity.rs | Specs expect the web rich editor and its toolbar; GPUI composer is a plain editor | 10 | `ade-v2-details-files` 40,87, `ade-v2-handover` 64, `ade-v2-notes` 98,120,134,152,189, `ade-v2-panel` 212, `ui-leftovers` 70 |
| main | UI harness | Spec drives the browser page (`webPage`) | 8 | `ade-v2-details-links` 193,206, `ade-v2-later` 72, `ade-v2-notes` 253, `ade-v2-task-file-edit` 183, `studio/grid-commit-in-flight` 153, `studio/studio-mcp-copy` 12,39 |
| main | UI harness | `text no mark records` guard | 2 | `studio/api-agent-access` 76, `studio/http-request-body` 69 |
| main | task band title bar | `title-drag` background is the band colour, spec expects transparent | 1 | `ade-v2-task-files-window` 198 |
| main | spec mocks | No mock for `GitService.RepoOpen` | 1 | `studio/tab-window-move` 197 |
| helper | `kira-ops` / proof window | Screenshot save and copy not ported (owner decision open) | 7 | `studio/proof-copy-all` 35,72,91,107, `studio/proof-stale` 105, `studio/proof-window` 540,563 |
| helper | behaviour | Element, state or value missing or different (first failing step) | 3 | `ade-v2-review-rereview` 157, `ade-v2-review-since` 107, `ade-v2-review` 503 |
| helper | UI harness | Spec reads a DOM attribute, class, CSS property or option GPUI marks lack | 3 | `ade-v2-review` 60, `studio/proof-task-band` 59,75 |
| helper | UI harness | Spec drives the browser page (`webPage`) | 2 | `ade-v2-review-deleted` 114, `ade-v2-review` 1238 |
| helper | task band title bar | `title-drag` background is the band colour, spec expects transparent | 2 | `ade-v2-review` 82, `studio/proof-task-band` 26 |
| wire | behaviour | Element, state or value missing or different (first failing step) | 1 | `github-links-browser` 59: fixed, passes and left the pending list |
| wire | UI harness | Spec drives the browser page (`webPage`) | 1 | `graph-blank-rows` 320: stays pending, it races the browser layout worker and GPUI has none |

State: `studio/tooltips` 75 and `studio/grid-commit-in-flight` 153 pass on GPUI and left the pending list.

Main GPUI rows, rerun on the chapter tip (line numbers have moved since the run above):

- Closed, green: `repos.rs` (29); behaviour except the rows below, `ade-v2-card-icons` 113 among them (fixed: hover
  actions read as hidden until hover or keyboard focus); `text no mark records` (2); title bar (1); mocks (1);
  `ade-v2-task-files-window` 218,230; `studio-mcp-copy` 12,39.
- Open, plain Markdown by owner decision: `ade-v2-details-files` 40,87, `ade-v2-handover` 64, `ade-v2-notes`
  112,134,148,166,203, `ade-v2-panel` 212, `ui-leftovers` 70; `[contenteditable]` in `ade-v2-archived` 89 and
  `ade-v2-notes` 185.
- Open, marks cannot express it: `ade-v2-notes` 81 (role `strong` inside Markdown) and 224 (option `level`, bullet
  text), `ade-v2-links-strip` 261 (`id`, `aria-describedby`), `ade-v2-proof-chain` 157 (`aria-roledescription`),
  `ade-v2-task-files-window` 22 (`class`), `ade-v2-last-said` 129 (line clamp), `ade-v2-task-title-line` 61 (line height).
- Open, `webPage`: `ade-v2-details-links` 193,206, `ade-v2-later` 72, `ade-v2-notes` 274, `ade-v2-task-file-edit` 183.
- Closed, green: `ui-leftovers` 601. The spec holds the format pass (`holdWork`), so the indicator shows. The frame
  cost was the test host's line probe, which re-highlighted the whole document each frame; the product draws no probe.
  It now parses once per text and styles the lines on screen.

Later: `ui-leftovers` 70 (notes toolbar) is deleted and off `gpui-pending.json`. Owner said in chat, relayed by the main
session, verbatim: "For notes i only care to rebder the md".

## Ten pending cases (proof 9, graph 1)

Run with `KIRA_UI_PENDING=include`. All ten stay in `gpui-pending.json`. No product code or spec changed.

Owner decision, proof screenshot save and copy not ported (`P962-port-audit.md` row F1). Cause: GPUI 0.3 draws a window
to an image only under `test-support` (`Window::render_to_image`), and `lint:crates` forbids that feature in the app.
Choices: guard exception, gpui patch or operating system capture, or drop the feature. A screenshot button that cannot
capture would be a stub, so none of the button or menu is ported.

| Case | First failing step | What it needs |
|---|---|---|
| `proof-copy-all` copy puts every tab on the clipboard | no `proof-shot` | button, capture, clip calls |
| `proof-copy-all` menu saves when copy is the default | no `proof-shot-more` | menu, capture, `SaveJpegTo` |
| `proof-copy-all` failed copy shows the error | no `proof-shot` | button, capture, status strip |
| `proof-copy-all` save stays the default | no `proof-shot` | button and menu only; same decision |
| `proof-window` missing location | no `proof-shot` | button and status strip; no capture on this path |
| `proof-window` saving does not wait on a failed step | no `proof-shot` | capture and save |
| `proof-stale` Reload is off while a screenshot runs | no `proof-shot` | a running capture |
| `proof-task-band` title bar structure | first action is `proof-folder-open`, spec expects `proof-shot` | the button |

- `ade-v2-proof-chain` markdown step at full height: missing mark tooling. The spec finds the drawing by
  `[aria-roledescription]`, which mermaid puts on its SVG. GPUI draws the diagram as an image, marks have no such
  attribute, and gpui 0.3 has no builder for it. The behaviour is there: with the locator swapped to `diagram-svg` in a
  temporary edit, the case passes (body 313 px, not clipped, drawing 247 px).
- `graph-blank-rows` relayout race: needs a browser. It probes the browser layout worker (`installLayoutWorkerProbe`
  calls `webPage`), and GPUI lays the graph out in place.
  Native counterpart: `crates/kira-git/tests/painted_row.rs`. GPUI had the same fault one level down: a press before
  the frame after a publish selected the row that moved under the pointer. Fixed: rows are pressed by identity.

## Web driver (15 failed)

All 15 fail again in one rerun with 1 worker. Causes not debugged; no comparison with an older tree.

State: every main row passes on the chapter tip (`slick-grid` in `ui-timing`).

| Owner | Spec and line | First failing step |
|---|---|---|
| main | `ade-v2-row-actions` 65 | `ade-estimate-num` not found |
| main | `studio/api-agent-access` 141 | test timeout 60 s |
| main | `studio/grid-copy-menu` 181 (projects `ui`, `ui-clipboard`) | 5, expected at most 4 |
| main | `studio/grpc-request-conflict` 88 | `grpc-dirty` stays after Save |
| main | `studio/http-history` 22, 246 | `http-status`, `http-diff-status-a` empty |
| main | `studio/slick-grid` 276 | frame pacing check false |
| main | `studio/tab-window-move` 524 | test timeout 60 s |
| helper | `repo-review-interaction` 238 | comment text not shown |
| wire | `graph-blank-rows` 241 | test timeout 60 s. Fixed: the spec waited for a frame under a frozen clock |
| wire | `repo-graph-badges` 133 (2 cases), 144 | `graph-svg circle` matches 4 elements. Fixed: the part names one circle |
| wire | `repo-graph-columns` 241 | row 3 not found. Fixed: the grid lost keyboard focus when the row scrolled out |

## Tier B look compare

132 states, 8,093 paired nodes, 183,945 values: 16,440 differ, 911 accepted, 0 dead accepted rows, 0 dumps missing. Web
`visual` 106 passed, GPUI `look` 106 passed. No light theme exists, so dark only (`P965.md`). Owner of the differences:
P965 (open). Report: `node_modules/.cache/kira-look/report.md`, not committed; rerun as in the app README.

Differences by state file: ade-plan-days 2,342; gallery 1,924; colour-band 1,880; ade-task-tint 1,049; ade-links 695;
connection-privacy 693; data-view 580; links-redesign 550; approvals 533; settings 498; api-grpc-response 457; shell 437;
console 423; exec-review 396; git-module 378; browse 377; the rest under 320 each.

## Close flush (real app, real sidecar, temporary script, not committed)

Close press on the only window hides it. After reopen:

- Request URL typed, not saved: in `kira.db` `tabs` 1.5 s after the press; shown after reopen and after quit and restart.
- Grid cell edit, staged: kept after reopen; not written to `kira.db`.
- Task note draft in the composer: kept after reopen; not written to `kira.db`.
- Repository file edit, unsaved: closing its window asks "Close window with unsaved changes".
- Quit key with the cell edit and note draft pending: app ends with code 0 and asks nothing, so both are lost. The
  web app does the same: its quit gate counts live work and unsaved repository files only (`useUnsavedClose.ts`), and
  both drafts live in memory only. Parity; nothing changed.

## Speed

`scripts/bench-gpui.sh`, 3 runs, median, lavapipe, release build. Limits: `apps/kira-space-gpui/bench/limits.json`.

- 5 MB split diff: 9,046 ms did not reproduce, no product code changed. State: closed, load on the box.
  `scripts/bench-gpui.sh diff-split`, 5 runs, at `ff21bd87bc`: median 6,810 ms (6,085 to 9,051), block 134 ms, RSS
  674 MiB, within the limit. 7 runs each, alternated: `8bbea8a51c` 6,259 ms, block 117 ms, RSS 972 MiB; `ff21bd87bc`
  6,193 ms, block 119 ms, RSS 669 MiB. `681ba01f3d` and `60267ecdbd` are not in `8bbea8a51c`, so neither made the
  figure. With 4 busy loops on the 4 cores, 3 runs take 7,684 to 9,196 ms. On an idle box one binary spends 7.0 to
  9.4 CPU seconds per run, so one run or three can differ by more than 1 s.
- Within limits: unified diff 7,310 ms; grid draw p50 6 to 14 ms (worst p95 18.5 ms, 200 columns jumping); graph draw p50
  2.4 to 4.7 ms, page append blocks at most 12.6 ms; terminal largest gap 32 ms; start 320 ms; idle draws 0; growth
  survivors 0, RSS spread 0.07 %.
- No steady-scroll case has a p95 over 33 ms (the bench reports p50 and p95, not the worst frame).
- Not run: task review with 300 files and collections tree with 5,000 rows (no bench subject). The diff case is 5 MB, not
  20,000 lines.
