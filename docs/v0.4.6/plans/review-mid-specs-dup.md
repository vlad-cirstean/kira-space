# Mid-chapter review: UI specs, harness, checks, vendor patches, cross-crate duplication

Base `e7c1453fb3`, tip `8b327c9d12`. Read from diff and source; nothing built, linted or run, so
scenarios are traced, not reproduced. Crate paths are relative to `apps/kira-space-gpui/crates/`,
spec paths to `apps/kira-space/tests/`.

Counts: 0 High, 6 Medium, 11 Low.

Coverage:

- Read in full: diffs of `apps/kira-space-gpui/specs`, `apps/kira-space/tests`, `scripts/checks`,
  `scripts/dedup`, `apps/kira-space-gpui/vendor`, `packages` and `apps/kira-space/frontend`, and the
  reason of every added spec-lock row.
- Cross-crate duplication: `docs/architecture/primitives.md`, `scripts/dedup/families.ts`,
  `codegraph_explore` per owner, plus a similarity scan over all functions of all crates. Pairs
  scored high were read; pairs that share only shape were dropped. A duplicate written in a different
  shape can still be missing here.
- Some duplicates predate the base. They count, as cross-crate duplication was asked for whole.

## 1. Architecture, maintainability, security

### F1 (Low) `gpui-form-submit` guard reads a whole file, so one `submits(` hides every other dialog in it

`scripts/dedup/families.ts:738-744`. The pattern is a `wholeFile` match with a negative lookahead for
the submit wiring. `kira-api/src/http/dialogs.rs` draws several dialogs and calls `submits(` at 512,
691 and 968.
Scenario: a new form dialog is added to that file without `submits`. Mod+Enter does nothing in it,
and the guard stays green because the file holds another `submits(`.
Fix: match per `impl Render` block, or count dialog shells against `submits(` calls per file.

### F2 (Low) `op-detail-stderr` accepted row accepts every answer

`apps/kira-space-gpui/specs/look/accepted.ts:519-528`. `web` and `gpui` gained the pattern
`^(yes|no)$`, the only values `present` has. The row looks bounded like its neighbours and bounds
nothing. It was unbounded before too, so this is no loosening.
Scenario: GPUI stops drawing the stderr box in an operation state. The look run still accepts it;
only the text checks in `ui/operations.spec.ts` and `ui/ops-git-hook.spec.ts` remain.
Fix: two rows, one `web yes, gpui no` and one `web no, gpui yes`, and compare the count of boxes.

Security: nothing real found.

## 2. Correctness against the web app

### F3 (Medium) Grid search finds whole words by Unicode boundaries, web and editor by ASCII ones

`kira-studio/src/search.rs:23-36` builds `\b…\b`; Rust's `\b` is Unicode aware.
`kira-editor/src/find.rs:17-29` builds `(?-u:\b)…(?-u:\b)` with the comment "ASCII boundaries, as the
web's expression has them". The web uses one `compileSearchPattern` for both
(`frontend/src/studio/editor/searchPattern.ts:18-24`, called by `findRanges.ts` and `page/scan.ts`).
Scenario: a cell holds `café`; search the grid for `caf` with Whole word on. Web matches, GPUI grid
does not. The same text in the cell editor's find bar matches. The two copies drifted.
Fix: one owner for text plus three toggles as a pattern, below both crates (for example `kira-core`),
with the ASCII boundary. `kira_editor::FindQuery` and `search::Query` use it. Add its
`primitives.md` row and a guard on `RegexBuilder::new` outside the owner (`kira-git-state/src/search.rs`
has its own rules and stays exempt).

### F4 (Medium) "a second confirmed delete goes out while the first is out" does not prove it

`ui/studio/document-write-states.spec.ts:89-102`. Each delete answers after 1500 ms. The only check
polls until two mutates were sent, with the default 5 s limit.
Scenario: the app starts to queue the second delete until the first one lands. The second leaves at
about 1.5 s, the poll sees 2, and the test passes. `stream-write-states.spec.ts:84-99` avoids this
with a 10 s delay.
Fix: hold the first reply (see F6) and assert two mutates before releasing it.

## 3. Nothing got looser: explicit check

Checked: removed or changed assertions, skips and tags, limits, baselines, accepted rows, exemptions,
spec-lock rows. Result: net stricter. `gpui-pending.json` fell from 33 to 2 entries. `gpui-style.json`
screen entries went to 0. `accepted.ts` rows gained `web`/`gpui`/`within` bounds and 3 were removed.
No test was skipped. New guard families start with baselines above 0, which counts old code and
loosens nothing. Notes without a toolbar and PNG proof pictures are owner decisions. Two new accepted
rows (table test ids, history badge) name a test id the web lacks and are bounded.
Raised limits: `pr.yml` job timeouts, checks-linux 20 to 30 min and app-macos 45 to 60 min; no
assertion depends on them. Four items below are weaker than before.

### F5 (Medium) Two mouse presses were replaced by keys, and no other spec presses those rows

- `ui/ade-v2-orchestrator.spec.ts:131`: `row.click()` on an `ade-card-child` row became
  `row.press('Enter')`.
- `ui/studio/grpc-request.spec.ts:203-204`: `.click()` on a `grpc-method-row` became `.focus()` and
  Enter.

A grep over all specs finds only text and count checks on both rows otherwise. The lock row for the
second says the lists "gain keys-only steps"; it lost the click.
Scenario: the press handler of a child row or a method row breaks on GPUI or web. Keyboard still
works, every spec is green, and a user cannot open the child or pick the method with the mouse.
Fix: keep the click in the original test and add the key press as a second step or case.

### F7 (Low) The task panel button check can pass without comparing anything

`ui/ade-v2-task-files-window.spec.ts:37-42`. A class equality plus `toContain('h-control')` became
equality of `data-slot`, `data-variant`, `data-size` and of `boundingBox()?.height`. Missing
attributes on both sides compare `null` to `null`, missing boxes `undefined` to `undefined`. The
control height itself is no longer pinned.
Scenario: both buttons change to the same wrong size; the test stays green.
Fix: assert each attribute is set, and assert the height is the control height.

### F8 (Low) Refresh by shortcut on a dropped connection lost its case

`ui/studio/grid-connection-drop.spec.ts:153` and `immediate-write-connection-drop.spec.ts:36,63`.
Both were written with the `viewRefresh` menu event and then changed to press the Refresh button,
because the GPUI window takes no such event. `grid-commit-in-flight.spec.ts:145` shows that
`page.keyboard.press('F5')` works on both drivers.
Scenario: F5 on a disconnected grid connects without reading, or connects twice. No spec sees it.
Fix: press F5 in one of the two cases.

### F9 (Low) New per-commit exemption in the spec lock has no trace of its approval

`scripts/checks/specLock.ts:221-222` adds `e2fc246a9e` to `PER_COMMIT_EXEMPT`: "the owner approved
it". No doc in the repo names that commit. The commit touches no spec, so no assertion is lost.
Fix: none in code. Orchestrator confirms the approval or records it in `SPEC.md`.

## 4. Performance and resource efficiency

### F6 (Medium) New write-state specs race a fixed reply delay, and wait it out

`document-write-states.spec.ts:38`, `keyvalue-write-states.spec.ts:40`, `upload-states.spec.ts:24`
(1500 ms), `stream-write-states.spec.ts:29` (2000 ms), `grid-connection-drop.spec.ts:190` (3000 ms),
all in `ui/studio/`. The control mock has `hold` (`ipc/support/types.ts:17`); the port stream mock has
only `delayMs` (`:26`).
Scenario: a loaded CI runner needs more than 1.5 s between the click and the read of `aria-busy`. The
reply is in, the busy state is gone, and the test fails without a fault in the app. On a fast runner
every case still idles for the full delay.
Fix: add `hold` and a release to `PortSnapshot` and `ui/studio/support/mockStream.ts`. Assert the busy
state, release, assert the result.

Crates and vendor patches: nothing real. `line_span_highlights` runs per drawn line only.
`after_tree_drops` queues behind earlier drops on one thread, as its note says.

## 5. Duplication across crates

### F10 (Medium) "Pick one of a few" toggle row is hand-wired in five crates

`review-mid-git-ops.md` F5 lists the `kira-ops` and `kira-git` sites. This is its cross-crate half: one
fix, one owner, one fixer.

Each copy builds `ToggleItem`s, sets `ToggleSize::KiraLg`, and must remember that a press on the
chosen toggle reports an empty list, which has to keep the value:

- `kira-ops/src/choice.rs:7` (new in this range), `kira-connect/src/mcp_tab.rs:42`,
  `kira-shell/src/settings/rows.rs:205`, `kira-git/src/repo_settings.rs:224`: four private `choice`
  helpers.
- Inline: `kira-connect/src/file_form.rs:529`, `mcp_settings/exec.rs:148` and `:267`,
  `mcp_settings/rule_dialog.rs:363`; `kira-api/src/http/settings.rs:241`,
  `environments/dialog.rs:510`; `kira-shell/src/settings/data.rs:53`, `settings/api.rs:164`;
  `kira-git/src/worktree_dialog.rs:415`.

Scenario, already real: `kira-ops/src/docker/edit_in_place.rs:280` forgot the rule. A press on the
chosen `GB` reads the empty list as "not gb" and switches the unit to MB (reported in
`review-mid-git-ops.md` F3; root cause is this missing owner).
Reuse search: `kira-ui/src/forms/choice.rs:915` `toggle_group` is the owner and has `multiple`, but
its single mode still hands out an empty list. `families.ts` has no family for it.
Fix: the single-pick constructor in `kira_ui::forms` that git-ops F5 asks for. It must also keep
`disabled_values` and `item_prefix`, which the connect sites need. Move the sites here with those of
git-ops F5. Primitives row, and a guard on `.first()` in a toggle's `on_change`.

### F11 (Medium) Config file dialog parts exist once for kira-ops and again in three crates

`kira-ops/src/config_pane.rs` owns `sources`, `unreadable`, `form_problem`, `text_editor`,
`save_failure`, `reread`/`adopt`, but is private to the crate. Copies:

- Refused save with Refresh and Overwrite: `kira-ops/src/config_pane.rs:303`,
  `kira-api/src/environments/dialog.rs:912-934`, `kira-connect/src/file_form.rs:263`,
  `kira-ade/src/draft_editor.rs:138`.
- YAML editor plus stored query: `config_pane.rs:132` and `environments/dialog.rs:133-150`.
- "Can't be read" bar: `config_pane.rs:251` and `environments/dialog.rs:812`.
- Read again, then drop or overwrite: `config_pane.rs` `adopt` and `environments/dialog.rs:306-331`.
- Dialog frame, `SaveFooter`, `submits` wiring: `kira-ops/src/automations/file_dialog.rs:505-543` and
  `environments/dialog.rs:976-998`.

Scenario: a change to conflict handling lands in one dialog and the environment, connection or ADE
settings editor keeps the old behaviour.
Reuse search: `primitives.md:248` already names one draft owner for these dialogs,
`kira-core/src/behaviour/config_draft.rs`; only the view half is not shared.
Fix: move `config_pane` beside it in `kira-core` (view side), first `save_failure` as it has four
copies, then the API dialog onto `ConfigPane`. Extend that row; guard `.conflict(` outside the owner
(`kira-review/src/file_view.rs:919` is a different case and stays exempt).

### F12 (Low) `data:execute` sends its own engine request

`kira-data/src/console/run.rs:105-141` repeats `broken` and `send` of `kira-studio/src/data.rs:60-88`:
engine lookup, decode, and the same three error texts. `data.rs` owns every other `data:` operation.
Scenario: a change of the reply handling in `send` misses the console.
Fix: `data::execute` in `kira-studio` through `send`; `Executed` moves with it. Guard
`engine.request("data:` outside `kira-studio/src/data.rs`.

### F13 (Low) Repository hide and remove are written twice

`kira-ade/src/repos.rs:271` `set_hidden`, `:362` `remove`, `:351` source lookup;
`kira-git/src/repo_list.rs:423` `set_hidden`, `:447-466` source lookup and its `remove`. Both close the
workspace and update `CodeRepos`.
They already differ: a failed hide or colour change shows above the ADE page, but the Git list only
logs it.
Scenario: the hide call fails from the Git panel menu. Nothing changes and nothing is said.
Fix: `set_hidden` and `remove` beside `set_repo_color` in `kira-core/src/repos.rs`, answering a result
both views show. Extend row `primitives.md:285`.

### F14 (Low) An inline edit is opened by hand in several places beside two helpers

`kira-core/src/view/tree_panel.rs:47` `rename_field` and `kira-api/src/environments/view.rs:103`
`inline_field` do the same: weak view for commit and cancel, build, focus on defer. More copies:
`kira-ade/src/links.rs:603`, `kira-git/src/repo_list.rs:897`, and by shape
`kira-ade/src/plan/edit.rs:150`, `kira-git/src/refs_popover.rs:280`.
The hand-written ones exist because both helpers drop the commit's result, so a refusal cannot keep
the field open.
Fix: one helper in `kira-core` whose commit returns the task, with `allow_empty`. Remove
`inline_field`. Guard `InlineEdit::new(` outside it.

### F15 (Low) Run outcome lines are built twice, and a third time for the report

`kira-ops/src/automations/outcome.rs:189-219` and `kira-shell/src/operations/runs.rs:89-119` build the
same summary, cost, denied tools and exit code lines from the same messages.
`kira-core/src/runs.rs:226-246` walks the same fields with report wording.
Scenario: a new outcome field shows in Automations and not in Operations.
Fix: `runs::outcome_lines` in `kira-core/src/runs.rs`, each line with its kind; both views draw it.

### F16 (Low) Smaller copies

- Strict percent decoding: `kira-terminal/src/paths.rs:88` and `kira-studio/src/api/template.rs:53`.
  Same behaviour today. Move to a shared crate both use.
- Module chords held while a module is shown: `kira-ops/src/automations/side.rs:205` and
  `kira-api/src/panel.rs:203`. Same clear, guard and register steps. A `ModuleChords` holder in
  `kira-core` beside `Commands`.
- Log followed by pushes: `kira-ops/src/automations/run_log.rs:44-76` and `kira-ade/src/setup.rs:78-107`
  repeat subscribe, id filter, `pushed`, `LogTail::load`. These are the only two callers. Give
  `LogTail` a `follow` that takes the push filter and the first page.
- Claim of a terminal no window holds: `kira-ade/src/sessions.rs:184-203` and
  `kira-review-window/src/review/agent.rs:52,181-196` build the same `TerminalSession` and call
  `adopt`. A `TerminalStore::claim(id, cwd, size, window)`.
- Blame byline (author, age): `kira-core/src/view/blame_status.rs:47-53` and
  `kira-review/src/blame.rs:97-114`. Put it in `kira-core/src/work/blame.rs`.

The agent terminal launch built in three crates is nit 3 of `review-mid-shell-core.md`; the footer of
popovers is nit 3 of `review-mid-ui.md`. Not counted here.

### F17 (Low) Spec mocks of a write are copied from spec to spec

`mutateOf` is defined in 9 specs under `ui/studio/`: `document-edit`, `document-write-states`,
`keyvalue-write-states`, `redis-edit`, `s3-object-edit`, `sqs-poll-visibility`, `stream-produce`,
`stream-write-states`, `upload-states`. `INVALIDATE` is copied in 8 of them, all but `upload-states`.
The filter for sent mutates is copied too (`mutations`, `sentMutates`, or inline). Four of these files
are new in this range.
Scenario: the write wire shape changes and each spec needs the same edit; `hold` from F6 would be
added file by file.
Fix: `support/writes.ts` with `mutateSnapshot(connection, path, ops, reply)`, `invalidateSnapshot` and
`sentMutates(stream)`. Do it with F6.
