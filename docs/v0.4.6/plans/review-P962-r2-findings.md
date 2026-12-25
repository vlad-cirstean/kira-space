# P962 packet review, round 2: findings

- Base: `480e1c1707`, tip covered by the last full review session ("review round 2", findings
  commit `51d7342e77`, removed at `54b74a66ba`). `review-P965-accepted.md` came later and covers
  `specs/look/accepted.ts` only.
- Tip: `24b73d6065`. 503 files, 17,966 lines added, 5,121 removed.
- Not covered: commits after the tip (`56604c3a44` to `31d069243f`); `apps/kira-space-gpui/harness`;
  compare code and mocks in `specs/look`. JSON baselines skimmed. Limit values read, not measured.
- Read from diff and source. Nothing built, linted, tested or run; no seeded breaks.
- Count: 1 important, 14 nits.

Paths are under `apps/kira-space-gpui/crates/` unless they start with `docs/`.

## Important

### 1. Wrapped log measures every line again on each width change, past its own cap (performance)

`kira-ui/src/log/lines.rs:517`, cap `MEASURED_LINES` at `:58`.

The cap is read once, when the wrapped list is created. A log mostly starts empty or short, so
`measure_all()` is chosen and stays while the log grows. Docker logs keep up to 20,000 lines
(`kira-ops/src/docker/logs.rs:36`). gpui measures the whole list again when its width changes.

Failure: open a container's logs with wrap on, let them pass 5,000 lines, drag the panel splitter.
Each step lays out every line, up to 20,000. The comment above the cap says this must not happen.
Second effect: lines spliced in after the first pass have no height, so the scroll end falls short.

Fix direction: decide by the current count on each splice, and change the list mode when it crosses
the cap.

## Nits: behaviour

### 2. Failed diff read drops an open review comment draft

`kira-review/src/diff_view.rs:201-203`. The error branch sets `State::Error` and `shown = None`. Next
good read builds a new view and layer. Failure: comment draft open, one refetch fails, Retry works,
typed text is gone. The good-read path keeps layer and draft on purpose. Web shows an error state
too, so this is no parity break. Keep the view and show the error over it.

### 3. Tab keys need a focus that keyboard use cannot give

`kira-ui/src/panel/tab_strip.rs:370`. The per-tab focus handle has no `tab_stop`; the other handle
of the file (`:331`) has one. Failure: Tab never lands on a tab, so Alt+arrow and Shift+F10 on a tab
work only after a mouse press focused it.

### 4. Script reference row stays editable in a disabled form

`kira-ops/src/repo_file/refs.rs:376` (remove unknown params) and the `ParamsForm` from `:229`. Only
the picker gets `self.disabled()` (`:311`). Web wraps all of it in `<fieldset disabled>`. Failure:
break the YAML, press Remove or type a param; the last decoded model is edited while the text does
not decode.

### 5. Base path dialog hides its failure

`kira-ops/src/repo_file/form.rs:413`. `let Ok(chosen) = result else { return }` drops the error.
Failure: folder dialog cannot open, Choose does nothing and says nothing. Same call in
`kira-ade/src/repos.rs:298` (`choose_folder`) shows the error; the two also repeat the
canceled/empty path filter. Share one helper.

### 6. Reference links in a proof with a table stop resolving

`kira-markdown/src/source.rs:187` (`blocks`, proof flavour). Source is cut at each top-level table
and each part parses alone. Failure: `[x][r]` above a table, `[r]: ...` below it; the link draws as
plain text.

## Nits: performance

### 7. Diff view counts lines of both texts on each draw

`kira-editor/src/diff/mod.rs:649-651` (`look`) runs `text.lines().count()` over both full texts per
render, each scroll frame included; `filled` (`:673`) rebuilds all fill decorations with it. Cost
grows with file size, not with visible rows. Count once where the texts are set.

### 8. Each script row clones and regroups all scripts on each draw

`kira-ops/src/repo_file/refs.rs:269-276`. Full `CustomScript` list cloned, grouped and turned into
picks once per row. Read by reference and build once per render.

### 9. Blame status of a closed window is never freed

`kira-core/src/work/blame.rs:93-108`. Own private `PerWindow` map beside the shared
`crate::per_window::PerWindow`, which `forget_window` clears on close
(`kira-app/src/window.rs:592`). Failure: entity and its reveal closure stay for each window opened
and closed. Use `PerWindow::of`.

## Nits: duplication

### 10. Hand-written scripts observer

`kira-ops/src/repo_file/mod.rs:126`. Same as `observe_scripts` in `kira-ops/src/automations/data.rs:39`,
same crate.

### 11. Two identical muted text helpers

`kira-shell/src/settings/mod.rs:217` (`muted`) and `kira-shell/src/settings/rows.rs:363`
(`muted_div`). Same body. Keep one.

### 12. Two shared seams have no primitives row

`docs/architecture/primitives.md`. `pick_select` (`kira-ui/src/forms/choice.rs:1103`) and
`module_start` (`kira-ui/src/controls/surface.rs:291`) are new, public and used by several files.
`CLAUDE.md` asks for the row in the commit that adds the seam.

## Nits: code and comments

### 13. Button records its slot twice

`kira-ui/src/controls/button.rs:581` adds `data-slot="button"` always; `:603-604` adds it again when
the caller gave none. `Mark::data` appends, so the mark holds two entries, and a caller's own slot
sits beside `button`. Drop `:581`.

### 14. Doc comments on the wrong item

- `kira-ops/src/automations/preview.rs:21`: describes `script_gone` (`:41`), sits on `script_title`.
- `kira-api/src/http/tables.rs:197`: describes `edit_form` (`:204`), sits on `promote_form`.
- `kira-git-state/src/session.rs:115`: "The backend's id, once open." describes `repo_id` (`:121`),
  sits on `host`.
- `kira-editor/src/view.rs:56`: describes `BLAME_GAP` (`:58`), sits on `FOUND_MARGIN`.

### 15. Row variant of copy button ignores `done`

`kira-shell/src/operations/detail.rs:373-387`. A caller that passes `row` must pass a `done` message
that is never shown. Make the two one argument, so the unused case cannot be written.
