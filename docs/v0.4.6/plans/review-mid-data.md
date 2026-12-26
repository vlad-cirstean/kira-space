# Mid-chapter review: kira-data, kira-grid, kira-editor, kira-markdown, kira-query

Base `e7c1453fb3`, tip `8b327c9d12`. Read from diff and source; nothing built, linted or run, so
scenarios are traced, not reproduced. Crate paths are relative to `apps/kira-space-gpui/crates/`,
web paths to `apps/kira-space/frontend/src/studio/`. Line numbers are the tip's.

Counts of what is open: 0 High, 1 Medium, 0 Low.

Coverage:

- Read in full: diff of the five crates (89 files, 6,663 added lines), with callers one hop out.
- Web twins read where behaviour could differ: proof window and screenshot, console results, data
  grid toolbar, stream view.
- Duplication: `docs/architecture/primitives.md`, `scripts/dedup/families.ts` and
  `codegraph_explore` per owner.
- Commits after the tip touch `kira-editor/src/monaco.rs`. F3 still holds there.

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
