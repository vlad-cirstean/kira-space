# P961 writer D review packets

Base `2f753a029`, branch `stream/p961-d`. Crates under `apps/kira-space-gpui/crates/`.

- D-1 | base `2f753a029` tip `6559fe45c` (D1 commits 0a1f6b98a to cbfeec36d, 6559fe45c; f008084d0 to 6eff5af0c in the same range are D2) | slice D1 | high | web ~3,950 (`git-core` folders) | pending: whole word is emulated (Rust `regex` has no lookaround or backrefs). Not ported, unused: `summarizeStatus`, `dirtyPathsFrom`, `flattenDiffRows` export, `mapDiffLineToRevision` export, `tagTargetCommit`, `coerceSettings`, `classifyTagCreate`.
- D-2 | tip `504026bd0` (f008084d0 to 6eff5af0c, 4196d84f4 to 504026bd0) | slice D2 | high | web ~5,200 (`git-ui/src/state`), plus `repoHolds` and `repoHeads` | pending: `detailActions`, `clipboardActions`, `asyncFailures`, the load, refresh and reveal announcements of `liveAnnouncements`, and `hostHandlers` (owner: whoever builds the detail pane, row menu and toolbar). No unit cases for `refs` and `repo`. `RepoState` is folded into `GitSession`; `repo.list` candidates not ported (bound view has no picker). `tagPush` and `tagDeleteRemote` left out: Go does not serve them. `loadProviders` not ported (no consumer yet).
- D-2b | 0912750dd | D2 leftovers: host requests, reveal, announcements, async failures | high | pending: `tagPush`, `tagDeleteRemote`, `loadProviders` as under D-2. No new unit cases for `refs` and `repo` (thin reads).
- D-3 | tip `14bfae1e1`, then 6a753f88b to HEAD (`git log --grep gpui chapter/v0.4.6..stream/p961-d`) | slice D3: painter, commit list view, columns, head bar and toolbar, banners, empty, blocked and no-repository panels, `RepoGraphView`, repo list, git module | normal | pending: search box and search toggle, refs popover (`branch-trigger`), pull, push and stash controls, repo rename and remove, worktrees and review tabs.
- D-4 | base `c811fa46a`, commits `git log 7cbc14180..238df6ec1 --grep gpui` plus the spec commits in that range | commit search, repository settings dialog, branch picker, graph date format, and every D finding of review round 1 but D-11 | high | web `SearchBox`, `SearchResults`, `RefsPopover`, `RepoList.vue`, repo settings dialog | pending: row actions, change request badges, rename and worktree creation in the picker (P962); checkout and post-checkout pull prompts are declined until their dialogs exist (`view.rs` `ops_changed`)

28 of 63 graph specs pass. The 35 that fail, by what they need:

- Detail pane (wave 2): `meta-subject`, `commit-meta`, `detail-region` cases in badges, columns, rewalk, keep-state 254, git-host-provider 60 and 115.
- Refs popover (P962 stream 3 or later): `repo-refs-popover` x5, refresh "branch picker marks a branch behind".
- Repository file tabs (the files slice): keep-state 90, 140, 209, 232, lifecycle "another mount's lease".
- Operations panel: failures "Operations shortcut". Repo settings button: git-host-provider 71. Settings date format: keep-state 191. ADE mocks on mode switch: keep-state 178.
- Writer C (harness or spec port): `graph-blank-rows` x4 and other `webPage` cases, `git-graph-plane` dials, `repo-last-active` unmocked git calls, `badge-icon` colour, branch-order "collapsed run" (the web puts `graph-collapsed-row` on the message cell itself).

## Notes for the reviewer

- Kept web behaviour: the auto-routed checkout never offers the post-checkout pull (`landedOnBranch` is assigned but unreachable). `Search::previous` with no active hit selects the second to last.
- Row geometry follows the git graph font size; the copy menu closes on a refresh.
- Deviations: the collapsed-row text is English as on the web (no catalog entry); the git upgrade command follows the build OS, not the user agent; `connection-state` reads `connected` once the window reset answers; the auto-fetch button has no tooltip; dashed edges are never emitted.
