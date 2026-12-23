# P961 writer D review packets

Base `2f753a029`, branch `stream/p961-d`. Crates under `apps/kira-space-gpui/crates/`.

- D-1 | base `2f753a029` tip `6559fe45c` (D1 commits 0a1f6b98a to cbfeec36d, 6559fe45c; f008084d0 to 6eff5af0c in the same range are D2) | slice D1 | high | web ~3,950 (`git-core` folders) | pending: whole word is emulated (Rust `regex` has no lookaround or backrefs). Not ported, unused: `summarizeStatus`, `dirtyPathsFrom`, `flattenDiffRows` export, `mapDiffLineToRevision` export, `tagTargetCommit`, `coerceSettings`, `classifyTagCreate`.
- D-2 | tip `504026bd0` (f008084d0 to 6eff5af0c, 4196d84f4 to 504026bd0) | slice D2 | high | web ~5,200 (`git-ui/src/state`), plus `repoHolds` and `repoHeads` | pending: `detailActions`, `clipboardActions`, `asyncFailures`, the load, refresh and reveal announcements of `liveAnnouncements`, and `hostHandlers` (owner: whoever builds the detail pane, row menu and toolbar). No unit cases for `refs` and `repo`. `RepoState` is folded into `GitSession`; `repo.list` candidates not ported (bound view has no picker). `tagPush` and `tagDeleteRemote` left out: Go does not serve them. `loadProviders` not ported (no consumer yet).
- D-3 | tip `14bfae1e1` | slice D3, painter only | normal | web ~375 (`rowSvg.ts`, `graphColumn.ts`) | pending, no owner yet: commit list view, columns, toolbar, search box, banners, empty and no-repository panels, refs popover, `RepoGraphView`, repo list open and select, git module registration, all 63 D3 specs (no spec run). `examples/graph` is kept: `specs/graph.spec.ts` launches it.

## Notes for the reviewer

- Kept web behaviour: the auto-routed checkout never offers the post-checkout pull (`landedOnBranch` is assigned but unreachable). `Search::previous` with no active hit selects the second to last.
- Not wired yet, belongs with the view: ref tips to `GraphView::reorder`, change request ancestry rebuild on a published graph.
- D3 blockers found: no slice can read the code repository records (`CodeRepos` is installed nowhere), and `Slice::tab_view` gets no window key. Many graph specs use `webEval` on the browser DOM, so their assertions need porting.
