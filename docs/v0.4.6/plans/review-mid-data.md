# Mid-chapter review: kira-data, kira-grid, kira-editor, kira-markdown, kira-query

Base `e7c1453fb3`, tip `8b327c9d12`. Read from diff and source; nothing built, linted or run, so
scenarios are traced, not reproduced. Crate paths are relative to `apps/kira-space-gpui/crates/`,
web paths to `apps/kira-space/frontend/src/studio/`. Line numbers are the tip's.

Counts: 0 High, 3 Medium, 6 Low.

Coverage:

- Read in full: diff of the five crates (89 files, 6,663 added lines), with callers one hop out.
- Web twins read where behaviour could differ: proof window and screenshot, console results, data
  grid toolbar, stream view.
- Duplication: `docs/architecture/primitives.md`, `scripts/dedup/families.ts` and
  `codegraph_explore` per owner.
- Commits after the tip touch `kira-editor/src/monaco.rs` and some kira-data views. F3 still holds
  there; every other finding's file is unchanged.

## 1. Architecture, maintainability, security

Security: nothing real found. Proof pictures draw step data only, escape every string and refuse
outside references. No secret reaches a log or an error in the diff.

### F1 (Low) Three writes are sent before the pending guard can refuse them

`kira-data/src/console/schema_dialog.rs:179`, `kira-data/src/stream/write.rs:141`,
`kira-data/src/view.rs:73` (`write_in` takes a running reply). `AsyncAction::run` refuses a second
call by never calling `work`, but here the request already left. Base `schema_dialog.rs` returned
early on `saving`; that check is gone.

Scenario: a second press on Save lands before the redraw that disables the button. Two
`SCHEMA_SERVICE_SET` calls go out, and the second answer is dropped. Today only the disabled button
prevents it: no other path to a double send was found, so this is a latent risk.

Fix: dispatch inside the `work` closure, as `AsyncAction` documents. `write_in` takes a closure that
returns the reply.

### F2 (Low) Orphan doc comment on `StreamView::caps`

`kira-data/src/stream.rs:85`. "The session the page was read under." documented `read_in`, which
moved out. It now heads the doc of `caps`.

Scenario: a reader takes `caps` for a session id.

Fix: delete the line.

## 2. Correctness against the web app

### F4 (Medium) Bare address in a proof picture is coloured as a link, and a tab before it can panic

`kira-data/src/proof/shot/prose.rs:24-54`, drawn by `frame.rs:129-130`. Two faults on one path.

- `inline` inks every `Node::Link` in `INFO`. In a proof step only bare addresses are still links,
  and neither the pane (`kira-markdown/src/view.rs:204`, no link drawn) nor the web
  (`proof/markdownRender.ts:11`, `linkify: false`) marks them.
- `words` expands tabs after the ink ranges are measured. Each tab before the address puts the range
  3 bytes too early. `wrapped` then slices `&text[run]` at an offset that need not be a char boundary.

Scenario: a paragraph `a<TAB>см. http://host/x`. The range starts 3 bytes early, inside `м`, and the
slice panics on the background task. The picture is never made and `finish` does not run, so
`running` stays set and no further screenshot starts; the panic may also end the app. Without a tab,
the address is blue in the picture and plain in the pane.

Fix: drop the ink from `Text` and `inline`; no proof node needs it. That removes both faults. If
colour is kept for a later use, expand tabs per node before measuring its range.

### F5 (Medium) Picture of the tab on screen opens documents the user closed

`kira-data/src/proof/shot/result.rs:275-281`. `documents` draws every document and field open and
never reads `saved.expanded`, which `step.rs:357` writes. The web photographs the live pane; it
opens all documents only on mount (`views/console/ConsoleResultGrid.vue:227`).

Scenario: a document step has 20 documents. The user closes the first ten, scrolls to the twelfth
and copies the tab. The picture applies that scroll offset to a list with everything open, so it
shows other documents than the pane. Fields closed inside a document are drawn open too.

Fix: hand the live `ListState` open sets of the active tab to the job, as `cell` already is
(`run.rs:88`), and draw closed documents as a head line. Other tabs open in full, as on the web.

### F6 (Low) A failed screenshot's message can vanish early

`kira-data/src/proof/shot/run.rs:186-190`, `216`, `247`. A finished run schedules `dismiss` after
10 s. Neither `start` nor `fail` cancels it. The web stops the timer on every new result and keeps an
error until dismissed (`proof/ProofShotStatus.vue`).

Scenario: Save all succeeds. Five seconds later the user runs it again and it fails after three. The
error strip goes two seconds later. A failed Reveal or folder choice within the 10 s goes the same way.

Fix: `self.hide.cancel()` in `start`, `fail` and `dismiss`.

## 3. Performance and resource efficiency

### F3 (Medium) Every edit rescans the whole text on the UI thread

`kira-editor/src/monaco.rs:528-532`, called from `update` and `update_batch`. `scan` copies the rope
to a `String`, tokenizes all of it, sorts the marks and searches it for addresses. There is no size
cap. JSON, XML, Redis and plain text have no marks, yet still pay for the copy and the address
search. The tree-sitter highlighter under it takes the edit incrementally.

Scenario: a console or file of several MB. Each key costs time and memory in proportion to the whole
text before the frame draws. Not measured. After the tip, SQL records a mark per token, so the cost
there grows.

Fix: keep the scan state per line and rescan from the edited line until the state matches again. A
smaller step: run `scan` in a debounced background task over the rope snapshot, shifting the old
marks by the edit until it lands, with a size cap. A `kira-bench` subject would hold the limit.

## 4. Duplication

### F7 (Low) Picture cell repeats the grid's kind colours

`kira-data/src/proof/shot/result.rs:192-198`. The match on `ColumnKind` equals
`ColumnKind::ink` (`kira-grid/src/lib.rs:159`) arm for arm.

Scenario: a grid colour changes; proof pictures keep the old one.

Fix: `if value.null { colours::FG_SUBTLE } else { kind.ink() }`.

### F8 (Low) Two `find_labels` build the same eight labels

`kira-data/src/find.rs:28` and `kira-editor/src/find_panel.rs:87`. They differ only in the close
button's words. `kira-api` already calls the editor's.

Scenario: a new toggle or a reworded label lands in one bar and not in the other.

Fix: give the editor's `find_labels` the close message as an argument and delete the copy.

### F9 (Low) `refuse_references` and `refuse_external` are one walk written twice

`kira-markdown/src/sanitize.rs:72-83` and `86-99`. Both parse, visit every element and refuse an
outside `href`. They differ in the loader check, in allowing `data:` and in a word of the message.

Scenario: a rule added to one gate, such as another reference attribute, is missed in the other.

Fix: one private function with the allowed `href` prefixes and a flag for loader elements.
