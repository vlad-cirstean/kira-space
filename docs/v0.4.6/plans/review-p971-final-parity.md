# P971 final delta review, second pass: parity fixes

- Base: `1ab2aca7c1`. Tip: `0b01b41b99`. Scope: code changes under `apps/kira-space-gpui` and what they touch, 139
  files, +1446 -685. Docs-only changes skipped.
- Findings of `review-p971-final-gpui.md` are not repeated.
- Method: read raw diff and source, `codegraph_explore` for callers and reuse, `primitives.md`, `families.ts`.
  CodeGraph index was stale for changed files, so those were read directly. No build, lint or test run: no finding is
  reproduced by a run.
- Counts: High 0, Medium 1, Low 5. No security finding. No performance finding.
- Paths below are under `apps/kira-space-gpui/crates` unless they start at the repo root.

## Medium

### M1. Locked review with a known git id is replaced by "open a repository" hint

- Dimension: correctness.
- Where: `kira-git/src/review.rs`, `Render for ReviewView`, the `(failed, blocked)` match.
- Fact: `blocked` is true for every `Answered` reply whose kind is not `ok`. `ReviewView::repo_id` falls back to
  `known_repo_id` for the same reply, and `opened` targets the locked branch with it. The `Failed` arm has the
  `locked` and `known_repo_id` test; the `Answered` arm lacks it.
- Scenario: review window or pane opened with a git id, path answers `notARepository` or `gitUnavailable`. The view
  loads the review, then draws "Open a repository first" over it, with no Retry. Before this diff the review was drawn.
  Web `ReviewView.vue` applies `props.target` and never sets `noActiveRepo` for a locked view.
- Limit: the backend may refuse the review reads when no hold of this window has that repository. Then the review's own
  error is what should show, not this hint.
- Fix: `blocked` only when `self.repo_id(cx).is_none()`.

## Low

### L1. Review Code chord on a shelved task opens its menu at the window corner

- Dimension: correctness.
- Where: `kira-ade/src/header.rs`, `review_code`; anchor written only in `kira-ade/src/plan/card.rs:74`.
- Fact: `PlanModel::card` also returns Later and Backlog cards. `shelf_row` (`kira-ade/src/plan/later.rs`) writes no
  anchor, so `head_anchor` gives zero bounds, or the last place the card had in a day band. Web has the same corner
  fallback (`useBranchPick.ts`, `openContextMenuAt(0, 0)`) when it finds no card head; the old position is GPUI only.
- Scenario: select a shelved task with two or more reviewable branches, press the chord. Menu opens away from the row.
- Fix: probe the shelf row's head with the same anchor.

### L2. Doc comment moved to the wrong function

- Dimension: architecture (docs).
- Where: `kira-ade/src/plan.rs`, `head_anchor`.
- Fact: "A tab stop for a row of the board" describes `stop`, which now has no comment.
- Fix: move it back to `stop`; describe `head_anchor` by its own purpose.

### L3. Git toolbar hand-rolls `measured` and `split_button_at`

- Dimension: duplication.
- Where: `kira-git/src/toolbar.rs`, `anchored`; `pull_anchor` and `push_anchor` in `kira-git/src/view.rs`.
- Fact: `anchored` is `kira_ui::controls::measured` plus `flex_none`. `split_button_at`, added in this diff, gives the
  chevron's bounds to its press. `open_pull_menu` and `open_push_menu` have one caller each, that press.
- Fix: use `split_button_at`; drop the helper and both fields. If the menu must hang under the whole button, keep the
  fields and use `measured`.

### L4. `gpui-query-open` still exempts five hand-rolled sites

- Dimension: duplication (guard).
- Where: `scripts/dedup/families.ts:336`. Sites: `kira-connect/src/file_dialog.rs:241,244`,
  `kira-connect/src/panel.rs:95`, `kira-api/src/environments/status.rs:43`, `kira-shell/src/config_sync/review.rs:112`,
  `kira-shell/src/settings/hosts.rs:708`.
- Fact: `review-p971-duplication-gpui.md` leaves them "for after parity push". That push has landed. The exemption is
  per file, so a new copy in any of them passes too.
- Fix: move them to `Query::open`, drop the exemption.

### L5. Menu key does nothing in the file view when the caret is scrolled away

- Dimension: correctness.
- Where: `kira-review/src/file_view.rs:1035`.
- Fact: menu opens only when `caret_bounds` is `Some`. `range_to_bounds` in gpui-base is documented to return `None` for
  a range not laid out or visible.
- Scenario: click a line, scroll it well out of view with the wheel, press the menu key. Nothing opens.
- Fix: fall back to the view's top-left corner, or reveal the caret first.

## Not verified

- Script row command tip together with a badge tip: whether both show at once.
- `keep_measured` inside virtual lists.
