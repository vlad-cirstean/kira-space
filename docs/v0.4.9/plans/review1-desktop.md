# v0.4.9 review 1, part B: desktop app and duplication

- Base: `ed13bccc29` (v0.4.7 merge, last reviewed content). Tip: `1eaececeef`.
- Scope: `apps/kira-space-gpui` (crates, patches, specs), its contract with the backend, duplication
  across desktop, phone and Go. Go and phone internals: part A.
- Method: diff and source read, call-graph search. Nothing built, linted or run. Unit tests and
  specs were not read line by line.
- Paths are relative to `apps/kira-space-gpui/crates/` unless they start with `apps/`.

Count: 0 critical, 1 medium, 3 low.

## Medium

### B1. Add-link draft is lost on task change and on hiding the side

`kira-ade/src/links.rs:310-320`, `kira-ade/src/panel.rs:380`, `kira-ade/src/archived.rs:92`; draft
map `links.rs:85`, writer `close_link_add` `links.rs:622`.

- `drafts` is keyed by task but lives in `Links`. `ensure_links` replaces the whole struct when the
  selected task changes. `panel.rs` and `archived.rs` reset it when the side hides.
- Failure: type a line in Add link on task A, press outside, select task B, return to A. The line is
  gone. Hiding and showing the side does the same.
- `ade.toggleTaskPanel` is a global chord. Pressed with the popover or a link card edit open, it
  drops that open text too, with no question.
- P985 asks for "line kept per task until filed" and "Typed text is never lost silently".
- Fix: keep drafts on `Panel` beside `link_writes`. Move an open add line there before each reset.
  A changed link card edit asks first, as its float does.

## Low

### B2. A held approval without a running session lights the wrong set of places

`kira-ade/src/plan.rs:721-728`, `kira-ade-state/src/activity.rs:100`, `kira-ade/src/status.rs` (`running`),
`apps/kira-space/internal/ade/worktreeprepare.go:283`, `apps/kira-space/internal/ade/taskcreate.go:67`.

- The task mark matches `origin.task` with a task id. `internal/dbmcp` fills it with the id, but
  `worktree.prepare` and `task.create` fill it with a title. Their requests never match a task.
- The status bar reads only `origin.session` of a running session.
- Failure, for a request with no running session record: an exec request lights the task but not the
  status bar; a prepare or create request lights neither. With a running session all marks work, as
  its id matches. P990 wants session, task and status bar lit.
- Phone `usePhoneBoard.ts:149` compares the same field and has the same gap.
- Fix: give `Origin` a task id field that every producer fills, keep the title for display, and
  match on the id. Status bar counts a held task that no running session covers.

### B3. Doc comment sits on the wrong function

`kira-ade/src/sessions_menu.rs:126-128`.

- The text about the session bar's one button is now the head of `leave_sessions_menu`'s doc.
  `sessions_menu_trigger`, which it describes, has none.
- Fix: move the two lines down to `sessions_menu_trigger`.

### B4. Stale and restating comments in the scale

`kira-ui/src/scale.rs:256`, `:274`, and the short docs such as `:699`.

- `SESSIONS_MENU_W` says `w-120` (480) but is 340. `TASK_STATUS_SHARE` speaks of status chips, which
  P990 removed; it now bounds the status text.
- "Radio size.", "Switch h.", "Palette w." and similar repeat the constant's name. The working
  agreement forbids that, and "h" and "w" are cut words.
- Fix: correct the first two, delete the restating ones.

## Duplication

No finding. Overlays go through `float`, presses through `press`, compact tabs through `tab_strip`;
new shared seams have `primitives.md` rows. The review thread state rule exists once in Rust and once
in TypeScript and both agree; two languages need it.

## Checked and sound

- Key value add form reopened during its write: `AsyncAction` refuses a second run.
- Operations facet menu reopened in place after each toggle: same menu, new items.
- Agent status over the limit: server refuses it, the field shows the error.
