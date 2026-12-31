# v0.4.9 review 2, part B: desktop app, wire contract and duplication

- Base: `ed13bccc29` (v0.4.7 merge, same as round 1). Tip: `8f9d1a8810`.
- Scope: `apps/kira-space-gpui` (crates, patches, specs), its contract with the backend, duplication
  across desktop, phone and Go. Go and phone internals: part A.
- Method: diff and source read, call-graph search. Nothing built, linted or run, so every failure
  below is read from code, not reproduced.
- Read first: every desktop commit after `1eaececeef`. Then behaviour against plans P985, P986, P987,
  P990, P991 and P998, and the larger UI spec changes.
- Not read: plans P988, P989, P992 to P997, P999, P1000 in full; smaller spec edits; Rust unit tests.
- Paths are relative to `apps/kira-space-gpui/crates/` unless they start with `apps/`.

Count: 0 critical, 1 medium, 3 low.

## Round 1 fixes

- B1: closed for the add-link draft and for the hide chord. One path to the same loss is left: C2.
- B2: closed. `taskId` is filled by all three request producers; board and status bar read it.
- B3, B4: closed.

## Medium

### C1. A comment sent again after a reopen reads Answered before the agent answers

`kira-git-state/src/review_comments.rs:38-48`, twin
`apps/kira-space/frontend/mobile/state/reviewThreadState.ts:6-10`.

- Both read Answered when `sent_at` is set and the last reply is the agent's. They never compare times.
- Reopen (`apps/kira-space/internal/gitreview/comments.go:285`) and `EditComment` clear `sent_at` and
  keep the replies. The next send stamps a new `sent_at`.
- Failure: agent replies or resolves, owner presses Reopen or edits the comment without a reply of
  their own, then sends. The thread says Answered at once, on desktop and phone. The owner reads the
  old answer as the new one and cannot tell which comments are still with the agent.
- The enum says Sent is "Sent and not answered". An owner reply hides the fault, as it becomes last.
- Specs stop at the reopen (`apps/kira-space/tests/ui/ade-v2-review.spec.ts:833`); none sends again.
- Fix: Answered only when the last agent reply's `at` is not before `sent_at`, in both twins. Add the
  resend case to the shared twin cases (`apps/kira-space/tests/twins/cases.json`), since this rule has
  no shared case today.

## Low

### C2. A push drops a changed link card edit without asking

`kira-ade/src/panel.rs:180-185` (`reveal_session`), called from `kira-ade/src/plan.rs:568-583`.

- `drop_card` clears `editing`. `ask_link_edit` guards only `PlanView::toggle_side`.
- `take_asked` runs from a phone launch or a notification press, with no press in the panel.
- Failure: owner edits a link's title; an agent is started for that task from the phone; the card
  closes and the text is gone. P985: edits of stored values ask, typed text is never lost silently.
- Fix: keep the card while its edit is changed. Pick the session under it, and drop only an unchanged
  card.

### C3. A link typed while the last one is being added is wiped

`kira-ade/src/links.rs:623-637` (`file_line`).

- The input stays editable while the add runs. On success the callback removes the task's draft and
  empties the input, whatever they hold by then.
- Failure: type link A, Enter, type link B before the answer. B disappears. The same happens to a
  draft typed after the popover was closed and opened again.
- The input half is older than this chapter; the draft half came with the B1 fix.
- Fix: clear each only while it still equals the filed text.

### C4. A gutter press drops a typed reply

`kira-review/src/review/layer.rs:356-373` (`toggle`) and `:383` (`open`).

- `toggle` closes the open thread, or replaces it with another line's, without looking at its mode.
- Failure: owner types a reply, presses the gutter of another line to look at it. The reply is gone,
  with no question. Compose and Edit lose text the same way; that is older. Reply mode is new here.
- Fix: one check on `Thread` (unsent text that differs from the stored text), asked in `open` and
  `close` through the shared discard question.

## Duplication

- Thread state is a deliberate twin, but without a shared case, unlike the other twins: see C1.
- No parallel implementation found. Reply reuses the compose box, the fit row and the last-said card
  have one owner each, and tabs, icon buttons and popovers go through `kira-ui`.

## Checked, no finding

- Wire: request origin, permission request event, four notice kinds. Rust and TypeScript lines match.
- A comment reload while a reply is typed: `follow` swaps the comment and leaves mode and input alone.
- Sessions menu: "No matches" shows with the New session row present; `rest_from` leaves it out.
- Removed wait chips: no reader left on desktop. Their specs, twin cases and unit tests went with them.
- Reworked specs keep a real assertion for the new behaviour. No skipped or disabled test.
- `FitRow` ends: each turn removes an item and stops at none.
