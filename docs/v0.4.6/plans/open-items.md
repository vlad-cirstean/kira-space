# v0.4.6 open items

Read at `09a5859c66`, 2026-12-26. Source, git log, greps, `codegraph_explore`, `check-conventions`,
`lint:gpui-style`, dedup ratchet. No build, no spec run. `?` marks a line taken from a note and not re-checked.
Paths under `kira-*` are in `apps/kira-space-gpui/crates/`.

## A. Needs owner

1. P968 removal "go" (`P968.md` 13.1). Also gated by the Mac list and the look result.
2. P967 Mac check: `P967.md` 14 steps, plus P964 Mac list, P965 "Owner Mac list", P966 Copy all and Save by hand.
   P967 questions 1 to 3 run on their defaults unless the owner says otherwise.
3. N28: exempt `21ec0ca9c` and `3af7cf879` or name another way. `check-conventions` against `main` still gives 14 hits.
4. GitHub ruleset required checks before any PR: list in `docs/PACKAGING.md`.
5. Optional: allow one `workflow_dispatch` of `pr.yml`. No CI run has proven P969 Part 1.
6. Four 1 MiB reads in flight: empty call p95 about 6 ms against 2 ms. Proposed: set the four-read limit at 10 ms.
7. Terminal: cell width 7.0 px against web 7.23; no cursor blink while focused (timer repaint at rest).
8. Plan Later shelf selected-row outline (`kira-ade/src/plan/later.rs`): the `list_row` move waits on a decision.

## B. Ready for a writer

Sets are file-disjoint unless said. B1 to B6 are crate sets.

1. **ADE** (`kira-ade/src`):
   - No Mod+Enter submit: `launch.rs`, `plan/ask.rs`, `port.rs`.
   - Mouse only: PR glyph `plan/row.rs`; task menu opens by right click only, `panel.rs`.
   - 10 errors drawn as toned text: `activity/audit.rs`, `plan/{edit,add,add_link}.rs`, `host_ops.rs`,
     `agents.rs`, `port.rs`, `links.rs`, `workflows.rs`, `launch.rs`.
   - Library `Tooltip`: `plan/pr_tip.rs`, `plan/tip.rs`.
   - `P965-check-holes.md` calls some of these fixed on `stream/p965-ade2`. The tree does not have them.
2. **Review** (`kira-review`, `kira-review-window`):
   - Errors by `note(Tone::Error)`: `review/agent.rs`, `review/mod.rs`, `review/removed.rs`.
   - Diff step button and retry banner built by hand, `diff_view.rs`. `?`
   - Files view: extra fold chevron on line 1; Source and Reading toggle has no border, `file_view.rs`. `?`
   - File view inline blame after the cursor line draws nothing. `?`
3. **Editor and diff** (`kira-editor`, `vendor/gpui-component/src/diff`):
   - Diff has no hatched filler for one-side lines. Says "unchanged lines" and drops context line 1.
   - SQL highlight colours change from the second line of a statement. `?`
   - Completion menu row height, width, kind icons. `?`
   - JSON key colour `#93c6e8`, web `#9cdcfe`. `?`
   - Large-diff memory, `P971-editor-memory.md`: step A landed. D, E, C and B (`malloc_trim` is in the bench only) are not.
     RSS is inside the 850 MiB limit.
   - `kira-editor/src/lib.rs` and `marks.rs` are also changed on `p971-main-items`; start after it lands.
4. **Git** (`kira-git`): compare file label 9 px right; split diff lacks the trailing empty line and overview ruler. `?`
5. **Ops** (`kira-ops`): Automations panel menu opens by right click only (`automations/side.rs`); Docker
   unavailable retry built by hand (`docker/unavailable.rs`); toned error in `automations/outcome.rs`.
6. **UI kit** (`kira-ui`, `kira-shell` settings):
   - Appearance font size does nothing outside its own page and the terminal (`P965-part2.md` 11.2).
   - Splitter draws an extra frame at first mount; long menu does not scroll to the highlight; `NumberInput`
     has no accessible label. `?`
   - `field_legend` returns a restylable `Div`; `Badge` still takes raw colours. `?`
   - Secrets editor (`kira-core/src/view/config_secrets.rs`): heading case, `gh-token` font, Delete colour differ from web. `?`
   - `kira-shell` and `kira-ui` `tool_button.rs` are also changed on `p971-main-items`.
7. **Review code command** (`kira-app`, review window): no window serves `ade.reviewCode`; menu item is greyed.
8. **Pending list** (specs, `gpui-pending.json`): 2 cases left. `graph-blank-rows` "relayout that races a scroll and a
   click"; `ui-leftovers` "notes toolbar toggles expose aria-pressed" (GPUI notes have no toolbar by owner decision).
9. **Look coverage** (`apps/kira-space/tests/visual`, mocks, `specs/look`): screens with no picture on either side:
   - Settings CLI tools, About, File types; MCP panes Connections, Scripts, Exec, Temporary variables; paste
     credentials and DataGrip dialogs.
   - Staged edits, truncated result, explain plan, Mongo and Redis consoles, non-hash Redis keys, SQS, document
     editor, file and diff editor.
   - Git search, worktree, force push and rebase dialogs, S3 upload.
   - ADE workflows, approvals, review commits tab, board narrow, session header, launch dialog.
   - Context menus, drag, hover, terminal selection, search and scrollback.
10. **Look differences** (look run at `3bc79aa38d`): every accepted row names a value or bound, and none is dead.
    `specs/look/compare.ts` still fails with 11473 unaccepted differences over 138 states. The GPUI run of
    `gallery.spec.ts` "controls" fails: `text no mark records: "No environment"`.
11. **Docs** (orchestrator or one writer):
    - SPEC P962 Result is stale: repository settings form and calendar button exist; pending list is 2.
    - `known-open-items.md` "response-formatting indicator has no passing UI spec" is stale: the case passes.
    - `handover/` predates P961; its own rule says delete it when done.

## C. Waiting on other work

1. P971 main items M1, M3, M4, M6, M8, M10, gRPC schema spawn: in flight on `p971-main-items` (`wt-2`, not landed).
2. Check holes R1 to R13 (`P965-check-holes.md`; no `gpuiBlocks.ts` yet) and their sites: after B1 and C1.
   Lower the style and dedup baselines in the same pass.
3. P965 Part 2 close (goal 3): after C2.
4. P965 Part 1 close: full look compare and benches again, after B and C1. Last numbers predate many fixes;
   done-when (equal within 1 px or accepted) was far from met.
5. P966: heavy batch H4, sampled packet review, full GPUI run (last recorded 139 failed, stale): after B and C1.
6. `check:phase` and GPUI suite for commits after `ff56fc2fad` and `27eba6f40e`: after C5's writers land.
7. P962 row Done, with `console-large-result` load sensitivity and the `ConfirmDialog` leak report either
   reproduced or dropped: after C6.
8. P967 packet D and row: after owner Mac check (A2).
9. P968: after A1, P965 and P967.
10. P969 Part 2 and P970 part (b) (docs, primitives, guards for the post-removal tree): after P968. P970 part (a) landed.
11. P970 `CLAUDE.md` Frontend text for the owner (`P970.md` 7): after P968.
12. P971 delta review, H6: last. The whole-app duplication review has no committed findings file for screen
    crates; only the `P971-*.md` plans and C1's list.
13. Vendored `gpui-component` and `gpui-base`: drop when upstream releases cover the patches.

## Checked and dropped

Review findings `review-P969-P964B1` (CI-1 to CI-4, CI-6, B1-1 to B1-3), `review-P965p2-f2` 2 and nits 11, 12,
the `review-P965-l0` important set (fix commits `a8cc5b34dd`, `c1645bc8f6`; findings not re-seeded), stale diff tab,
repo settings form, stream calendar button, masking prompt, services Run, NFC path, ADE Later family chip focus,
ops schedule target submit, git submit footer and boot error, data popover forms, look goals 1 and 2.
