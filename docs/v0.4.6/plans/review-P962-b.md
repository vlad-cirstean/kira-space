# P962 stream B packets

- base `b4269f5a6`, tip `c822d7b83`; B1 changed-files tree, commit detail pane, view head facts, repository hide/show/remove, D-11; high tier (one additive `kira-ui` change); web lines 1386 (`DetailPane`, `CommitMeta`, `FileTree`, `FileTreeToolbar`, `fileTreeModel`); `rs.prod` 62 against baseline 30, no clone in a stream B file (inherited from the chapter tip); specs `repo-graph-*`, `repo-commit-*`, `graph-blank-rows`, `git-panel-hidden` 57 of 64; tests `kira-git-state` 50, `kira-review` 4, `kira-git` 1; keys left: 3 `git-panel-tab` (Review tab body, B5), 6 `repo-graph-keep-state` and `repo-graph-lifecycle` (file view, B2), 1 `graph-blank-rows` race (drives the web layout Worker; GPUI lays out in place).
- base `b4269f5a6`, tip is this line's parent commit; B2 part 1 (file view over `FileIo`, repository and local file tabs, blame) and AB-8 to AB-18; high tier for blame and the graph's store copy; web lines: `RepoFileView`, `LocalFileView`, `blameAnnotation`; `rs.prod` within baseline; specs `repo-graph-*`, `repo-commit-*`, `graph-blank-rows`, `repo-file-edit`, `git-panel-hidden` 63 of 73; tests `kira-git-state` 50, `kira-review` 4, `kira-git` 1; keys left: opened-files window specs (O4), 1 `git-start`, 1 race; B2 rest: diff tab, multi-diff, `git-start`, Markdown preview proof.
- base `9c122747d`, tip is the commit holding this line; B2 part 2 (`repo-diff` and `repo-multi-diff` tabs, `git-start`); high tier for the revision reads; web lines: `RepoDiffView`, `RepoMultiDiffView`, `useDiffEditor`, `GitStart`; `rs.prod` within baseline; specs `repo-workspace`, `repo-file`, `opened-file`, `repo-graph-*`, `repo-commit-*` 63 of 98, every failure still listed as pending; tests of `kira-review`, `kira-git`, `kira-git-state` pass.

## D-11

Plan plus layout at 100,000 commits took 19 to 21 ms, over one frame. From 50,000 rows the graph is built off the UI thread; the old
rows stay on screen until the new plan is ready. Below that it is built in place.

## B1 signature review of `kira-review`

Read against `packages/git-ui` `FileTree.vue` and its users, and `ade/v2/files` (`AdeFileTree.vue`, `AdeFileTreeRow.vue`,
`fileTreeModel.ts`).

Holds for both: `tree::file_rows` takes rows the host has already flattened and reports `TreeEvent`s. It reads no `FileChange`. ADE's
lazy folder listing and name search build their own rows, keep their own expanded set and selection, and load on `Toggle`. Unchanged
files pass `status: None`. Click previews (`Select`), Enter and double click open for good (`Open`), as in ADE. Testid `ade-files`
yields `ade-files-row`. `ChangedFiles` is the git-only layer on top; ADE's Files tab does not use it.

Gaps for ADE, none needed by a git user, so none built:

- Status look. ADE tints and strikes the file name, shows no letter, and puts `data-status` on the row. Needs a second look for
  `Kind::File` status. Stream G adds it with its first use; the only other constructors are in `kira-git`.
- Sticky parent folders. `virtual_list` has none. Frozen crate, requested from O.
- File type icons. `file_icon` is already requested from O.

Seams later slices must keep open for ADE:

- File view (B2): the core takes reads, writes, blame and the reading-mode setting from a trait, and takes the testid prefix. Web
  users `RepoFileView`, `LocalFileView` and `AdeFileViewer` differ only there.
- Diff with threads (B5): the diff and its threads come from a source trait, as `reviewSource.loadDiff` does.

- B5 packet 1: base b73903a05, tip 5321edf9b, tier high. Slices: review tab (commits, files, comments, reviewBranch
  menu item); split and column resize values; repo specs answering git calls through the stream mock; file filter
  placeholder language and status letter class. Web lines not counted. `lint:dup` `rs.prod` 1117 over baseline 30, no listed
  clone in B5 files. Specs passed: repo-review-interaction (all but one), git-bound-review (2 of 4), repo-resize,
  repo-workspace (8 unpended), list-keyboard git repo list, copy-coverage-git. Keys left: see `requests-P962.md`.
