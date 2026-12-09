# P863 amendment: task Files window lists disk, not git

Row: `SPEC.md` P863, part (1) `.env` files. Owner 2026-12-09, verbatim: "I don't think any file viewer
should use git. It should read what's on disk."

Supersedes in `P863.md`: section 1 "Fix" and "Security reasoning" (the second `ls-files` spawn,
`isEnvFile`), the `.env` parts of section 6 (`TestTaskFilesEnv` oracle, `list#env` UI spec), the git.md
bullet of section 7 and risks 1 to 3 of section 10. Sections 2 and 3 (menu, Files button) stand and are
already landed (`baacf87aa`, `32a6fe244`). One Sonnet implementer, sequential, on top of the current
branch head; it removes the landed `EnumerateAll` env spawn (`fc17cc7d1`) with new commits, no history
rewrite.

## 1. Blast radius: which viewers enumerate through git

Checked with `codegraph_explore` and greps on this tree:

- `codeworkspace.EnumerateAll` (`git ls-files`) has two callers: `ListFiles` (only `TaskBoard.TaskFiles`,
  the task Files window tree) and `Search` (only `runSearch`, only `AdeTaskService.TaskFilesSearch`, the
  same window's content search). Nothing else lists files through git.
- Opened-file viewers read disk already: `AdeFileViewer` through `TaskFileRead`, `RepoFileView` worktree
  tabs through `CodeWorkspaceService.ReadFile`, `LocalFileView` through `OpenedFilesService`; all go
  `fileservice` then `codeworkspace.ReadFileIf`. No change.
- `RepoFileView` revision-pinned tabs read a blob through git `file.read` at a commit. That is a commit's
  content, not the worktree; git is the only source. No change.
- No project file tree exists outside the task Files window (P691 moved it there). `ls-tree` callers
  (`porcelain/stash.go`, `configsync/mirror.go`) list git objects, not a viewer.

So "any file viewer" changes one surface: the task Files window tree, its name filter and its content
search. Git stays for what is git state by definition: status badges, blame, diffs, revision reads.

## 2. Design

### Listing: lazy per-directory readdir

Decision: one `readdir` per folder the user opens, never a full walk for the tree.

- Why not a full walk: `fileservice.Walk` is depth-first in name order. `node_modules` sorts before
  `src`, a typical JS worktree holds 100k to 400k files there, so a 200,000 cap would truncate `src`
  away. Breadth-first only moves the cut. Lazy listing has no such cliff: a folder's cost is paid only
  when opened, and one folder over the cap is the only truncation left.
- Root shows collapsed, as today (P765), so the first paint is one `readdir` (well under 1 ms) plus the
  status spawn, against two `ls-files` spawns plus status today.

### Walking library

Guard G8 bans direct `os` file calls and `filepath.WalkDir` outside `internal/fileservice`, so every
listing goes through the worktree's rooted `fileservice.Service` (`codeworkspace.Files(root)`):
`ReadDir(dir)` for the tree, `Walk(".", …)` for find and search. Both run on `os.Root` (stdlib) and
report each entry's own `Lstat` info. No new dependency. No ignore engine of any kind (none hand-rolled,
none imported).

One additive fileservice change: `WalkOptions.SkipUnreadable bool`. Today a `readdir` failure anywhere
fails the whole walk (`walker.dir`); a root-owned folder (a Docker volume in the worktree) would then
kill every search. With the flag, a subfolder whose `readdir` fails with `fs.ErrPermission` is skipped;
the walked root failing still returns the error. Its only callers are the two walks below.

### Symlinks

- An entry's kind comes from `Lstat`: a symlink, to a file or a folder, lists as a file row (`dir:
  false`). Parity with today: `ls-files` lists a symlink as one path.
- The tree never expands a link; walks never descend one (`Walk` recurses on `Lstat` `IsDir` only). No
  loop is possible (`self -> .` lists once as a file) and no walk leaves the root.
- Opening a link row reads through the `Contain` policy: inside the root it shows the target, outside it
  answers the existing `E_BAD_REQUEST` (`badPath`). A `TaskFiles` call naming a link as `dir` resolves
  through `Contain` too: inside lists the target folder, outside is `E_BAD_REQUEST`. `os.Root` closes the
  swap race (fileservice rule 2).

### `.git`

- Skip list: `.git` only, at any depth, file or folder (a linked worktree's `.git` is a file; a nested
  repo's `.git` is a folder). Predicate: existing `codeworkspace.InGitDir` (case-insensitive segment
  match, so `.GIT` on macOS and Windows is caught).
- Listing drops such entries; `Walk` gets `SkipDir: InGitDir` and the callback drops `.git` files;
  `TaskFiles` with a `dir` inside `.git` answers `E_BAD_REQUEST`.
- New: `TaskBoard.TaskFileRead` refuses an `InGitDir` path first, as `TaskFileWrite` does, wrapped as
  `ErrBadPath` (`E_BAD_REQUEST`). The listing no longer omits `.git` implicitly, so the read side gets
  the same explicit guard. P861 guards (`TaskFileWrite` `ErrGitDir`, `ErrBinary`, `notOnHost`, hash
  conflict) are untouched.
- No other dot-folder skip (`.hg`, `.svn`, `.idea` list): owner said disk.

### The 200,000-path IPC cap

`MaxListedFiles` keeps its value and its reason (one IPC payload). It now bounds two things: entries of
one folder (`DirListing.Truncated`) and paths of one find answer (`FoundPaths.Truncated`). The existing
`ade-files-truncated` alert shows when the root, any open folder or the find answer is truncated; its
text ("The worktree has more files than the list shows.") stays true. No new i18n key.

### Name filter: backend find

Today the filter folds an in-memory full listing; a lazy tree has no full listing. Filtering only loaded
folders would quietly narrow a working feature, so the filter moves to the backend:

- `codeworkspace.Find(ctx, files, query)` walks the worktree (shared walk, below) and returns every
  path, file or folder, whose base name contains `query`, case-insensitive (`strings.ToLower` after NFC,
  `golang.org/x/text/unicode/norm`, already a dependency through `gitpath`), capped at `MaxListedFiles`.
  Same match rule as today's `nameLower.includes(query)`.
- The frontend builds the filtered tree from those paths with the existing `buildTree` (extended to take
  `{path, dir}` so a matched folder shows) and `flatten` with the query, so ancestors force-expand and
  rows read exactly as today.
- Cost: a `readdir`-only walk, no file reads. Estimate from typical `readdir` cost (1 to 3 µs per entry
  warm): about 0.3 to 1.5 s on a 400k-entry tree, seconds cold. Debounced by `TIMING.search` as today.
- One find per session at a time: `Session.BeginFind(ctx)` cancels the previous find, like
  `BeginSearch`; both use one private `begin(slot *context.CancelFunc, parent context.Context)` helper.
  `Close` cancels both. A superseded find answers `E_CANCELLED`; its query key is no longer observed.

### Content search

- `Search` drops `EnumerateAll`: its producer goroutine runs the shared walk and feeds each file path to
  the workers as the walk reaches it, so first results arrive before enumeration ends and Stop or
  `Session.Close` ends the walk too (the callback returns `runCtx.Err()`). A walk error other than that
  cancel is returned after the outcomes drain.
- Default: every file on disk under the root, no ignore files, skip list `.git` only. Why: the owner's
  rule; tree and search agree (every hit is a row the tree can reach, every row is searchable), which is
  also what fixed `.env`. Bounds already in place: `MaxSearchMatches` (10,000), `MaxMatchesPerFile`,
  `MaxSearchFileBytes`, binary and long-line gates, Stop, at most 8 workers. No file-count cap: the run
  streams and is cancellable, and a cap would hide files silently.
- Declined: ripgrep (an extra binary to ship on three OSes; its default honours ignore files, and with
  `--no-ignore` it only adds speed to the same walk). Honouring `.gitignore` through a library
  (go-git's `plumbing/format/gitignore`, Apache-2.0): reintroduces git's view the owner rejected.
- Cost, stated: a rare-term search now also reads `node_modules`, `target`, `dist`. Remedy stays the
  known open item (include/exclude glob filter), reworded in section 6.
- Symlinked files: scanned through `scanFile` and the `Contain` Service as today (escape counts in
  `FilesSkipped`); a link to a folder fails the open and counts as skipped.

### Shared walk

One unexported `walkTree(ctx, files, fn func(rel string, dir bool) error) error` in
`codeworkspace/walk.go`: `files.Walk(".", WalkOptions{SkipDir: InGitDir, SkipUnreadable: true}, …)`,
drops `.git` files, checks `ctx.Err()` per entry. `Find` and `Search` both call it; nothing else walks.

### Status badges without enumeration

- Status becomes its own call: `AdeTaskService.TaskFilesStatus(BranchArgs)`, body the existing
  `statusOverlay` (exported as `codeworkspace.Status`), one `git status --porcelain=v2` spawn. It is git
  state by definition, not listing; it was already a separate spawn. Separate TanStack query so
  expanding a folder never reruns git.
- Rows look badges up by path as today, so they work for whatever is loaded. Two small fixes the lazy
  tree needs: `Status` trims the trailing `/` git gives an untracked folder (`--untracked-files=normal`),
  so the collapsed folder row shows `?` (today no row ever matched `newdir/`); the frontend lookup falls
  back to `path.normalize('NFC')` (macOS: disk may hold NFD, git reports NFC with
  `core.precomposeunicode`).
- Ignored files carry no badge (status runs without `--ignored`). Intended.

### Paths, case, platforms

- Names are disk bytes, never normalized, joined with `/` (fileservice `Walk` already does; `ReadDir`
  returns base names). They round-trip to disk on every OS.
- Windows and macOS case-insensitive volumes: names list as stored. A case-only rename done outside git
  can miss its badge (git keys by index case). Accepted, no fix.
- Non-UTF-8 names on Linux lose bytes in JSON, as with `ls-files` today. Parity, no fix.

### Host tasks

A host task's worktree is a host path (`hostWorktreeOf`, `/kira/work/wt/<repo>/<branch>`).
`taskSession` opens it locally, so today `git ls-files` runs on this machine in a folder that does not
exist and the call fails; the window shows `HostNotice`. After: `codeworkspace.Files(root)` fails the
same way (`Existing: true`). Nothing lists through git or the runner on a host, before or after; no
host reach is added. Status keeps using the local `Repo.Runner()` as today. Behaviour unchanged.

## 3. Wire and code changes

Go, `apps/kira-space/internal/codeworkspace`:

- Delete `enumerate.go` (`EnumerateAll`, `splitNul`, `isEnvFile`), `ListFiles` and the `FileListing`
  struct in `files.go`.
- New `list.go`: `FileEntry{Name string; Dir bool}`, `DirListing{Entries []FileEntry; Truncated bool}`,
  `ListDir(files, dir) (DirListing, error)` (`InGitDir(dir)` refused; `ReadDir`; drop `.git` entries; a
  missing non-root folder answers empty entries), `FoundPath{Path string; Dir bool}`,
  `FoundPaths{Paths []FoundPath; Truncated bool}`, `Find(ctx, files, query)`.
- New `walk.go`: `walkTree`.
- `files.go`: `statusOverlay` becomes exported `Status(ctx, s)` with the trailing-slash trim; comments
  that name `ls-files` or "the tree's" listing are rewritten.
- `search.go`: producer uses `walkTree`; file header and `Search` comments drop `ls-files`.
- `session.go`: `findCancel`, `BeginFind(ctx)`, private `begin` shared with `BeginSearch`; `Close`
  cancels both.

Go, elsewhere:

- `internal/fileservice/fileservice.go` + `list.go`: `WalkOptions.SkipUnreadable`; package doc rule 7
  gains one clause.
- `internal/ade/taskfiles.go`: `TaskFiles(ctx, branchID, dir)` returns `TaskFileDir{DirListing; Root;
  Main}` (`files.Path(dir)` then `ListDir`, escapes through `badPath`); new `TaskFilesStatus`,
  `TaskFilesFind`; `TaskFileRead` `InGitDir` refusal. Remove `TaskFileListing`.
- `internal/bridge/adetask_files.go`: `TaskFiles(ctx, AdeTaskFilesDirArgs{BranchID, Dir})` returns
  `AdeTaskFileDir{Entries, Truncated, Root, Main}`; `TaskFilesStatus(ctx, adewire.BranchArgs)` returns
  `AdeTaskFileStatus{Status}`; `TaskFilesFind(ctx, AdeTaskFilesFindArgs{BranchID, Query})` returns
  `codeworkspace.FoundPaths` (`Query` required; `context.Canceled` maps to `E_CANCELLED`). One private
  helper does validate-id, board call, `adeTaskError`, so the three methods are not near-copies.
  Remove `AdeTaskFileListing`.
- Wails bindings regenerate (`sh scripts/prepare-worktree.sh`, `docs/DEV_ENVIRONMENT.md`).

Frontend:

- `bridge/index.ts`: `adeTaskFiles({branchId, dir})`, `adeTaskFilesStatus`, `adeTaskFilesFind`, each
  defaulting nullable arrays and maps. `ade/v2/wire.ts`: `TaskFileDir`, `TaskFileStatus`,
  `TaskFilesFound`; remove `TaskFileListing`. `packages/shared/domain/repo.ts`: remove `FileListing`
  (its only user was `TaskFileListing`; confirm with grep).
- `files/useTaskFiles.ts`: replace `useTaskFilesListing` with `useTaskFileDirs(branchId, dirs)`
  (`useQueries`, key `['adetask','files',id,'dir',dir]`), `useTaskFilesStatus` (key
  `['adetask','files',id,'status']`), `useTaskFilesFind(branchId, query)` (`enabled` on a non-empty
  query, `placeholderData: keepPreviousData`). Same `staleTime: 0`, `refetchOnWindowFocus: true`.
  Export `taskFileStatusKey` and `taskFileDirKey` (replace `taskFileListKey`).
- `files/fileTreeModel.ts`: `FileNode` gains `loaded`; new `treeFromDirs(dirs: Map<string,
  FileEntry[]>)` builds nodes for loaded folders (an open folder not loaded yet has no children and
  `hasChildren` stays true); `buildTree` takes `{path, dir}`; `flatten` unchanged apart from
  `hasChildren` and the NFC status fallback. `markRaw` stays.
- `files/AdeFileTree.vue`: open folders = `''` plus expanded folders whose every ancestor is expanded;
  filter empty uses `treeFromDirs`, else `buildTree(find.paths)`; status from the status query.
  `ade-files-row` `data-path`, keyboard navigation and virtual rows unchanged.
- `files/AdeTaskFiles.vue`: error from the root folder query; truncated alert from root, open folders or
  find; Refresh keeps invalidating the whole `['adetask','files',id]` prefix, as today.
- `files/AdeFileViewer.vue` `onSaved`: invalidate the status key and the parent folder key.

## 4. File ownership

One implementer owns all:

- `internal/fileservice/fileservice.go`, `internal/fileservice/list.go`
- `apps/kira-space/internal/codeworkspace/{enumerate.go (delete),list.go,walk.go,files.go,search.go,session.go}`
- `apps/kira-space/internal/ade/taskfiles.go`, `apps/kira-space/internal/bridge/adetask_files.go`
- `apps/kira-space/internal/flows/adeflow/taskfiles_test.go`,
  `apps/kira-space/internal/flows/adeflow/taskfiles_edit_test.go` (only if it calls `TaskFiles`)
- `apps/kira-space/tests/contract/ade-task-files.json` (written by `KIRA_CONTRACT=write`)
- `apps/kira-space/frontend/src/bridge/index.ts`, `frontend/src/ade/v2/wire.ts`,
  `frontend/src/ade/v2/files/{useTaskFiles.ts,fileTreeModel.ts,AdeFileTree.vue,AdeTaskFiles.vue,AdeFileViewer.vue}`,
  `packages/shared/domain/repo.ts`
- `apps/kira-space/tests/ui/{ade-v2-task-files.spec.ts,list-keyboard.spec.ts}`,
  `tests/ui/support/{adeV2.ts,mockRuntime.ts,ipcChannels.ts}`, `tests/visual/ade-task-files.spec.ts`
- Docs in section 6.

## 5. Steps and commits

1. fileservice flag. Commit `feat: fileservice walk can skip unreadable folders`.
2. Backend: codeworkspace list/find/walk/status, search producer, session find slot, delete
   `enumerate.go`, board and bridge methods, `TaskFileRead` `.git` refusal, bindings. Commit
   `feat: task Files window lists and searches disk, not git` (body names the `TaskFiles` wire change;
   frontend and backend ship in one binary, so no `!`).
3. Flow tests and contract (section 7), `KIRA_CONTRACT=write`, rerun without it. Commit
   `test: ade-task-files disk listing contract`.
4. Frontend: bridge, wire, queries, tree model, tree and window. Commit
   `feat: lazy disk tree and backend name filter in the task Files window`.
5. UI and visual specs, mocks. Commit `test: task Files disk tree specs`.
6. Docs. Commit `docs: task Files window reads disk`.
7. Checks (section 8); fix every finding in the same pass.

## 6. Docs

- `docs/architecture/git.md`: line "The file list comes from codeworkspace.EnumerateAll …" becomes the
  lazy `readdir` listing (`ListDir`, `MaxListedFiles` per folder and per find, `.git` skipped,
  symlinks as file rows, never followed); the service list in the "project file view" bullet adds
  `TaskFilesStatus` and `TaskFilesFind`; "Code search uses … git ls-files …" becomes "a fileservice
  walk"; "Search enumerates files with the same codeworkspace.EnumerateAll …" becomes: walks disk,
  no ignore files, skips `.git` only, so ignored and vendored trees are searched. State the owner rule
  once: task Files listing never uses git; git only for status badges, blame and revisions.
- `docs/architecture/task-files.md` Files window bullets: tree reads disk folder by folder; `.git`
  hidden and unreadable.
- `docs/architecture/known-open-items.md`: rewrite the "search has no include/exclude filter" item:
  search covers every file on disk except `.git` (ignored trees such as `node_modules`, `target`,
  `dist` included), remedy unchanged (glob library plus two-field UI, deferred whole). Drop its
  `EnumerateAll` pointer.
- `site/src/content/docs/docs/space/agents.mdx` "Files window": shows every file on disk, ignored ones
  such as `.env` and `node_modules` included, `.git` hidden. Merge with P863 section 7's site edit
  (Files button, task menu); one edit.
- `docs/history/` never touched.

## 7. Tests (e2e split on contract `ade-task-files`)

Backend, `internal/flows/adeflow/taskfiles_test.go`. Oracle is the disk (`os.ReadDir` in test code)
minus `.git`, never git:

- `TestTaskFiles`: `args:AdeTaskService.TaskFiles` = `{branchId, dir: ""}`; root names equal the
  disk's minus `.git`, `src` is `dir: true`, the existing `escape` symlink lists as `dir: false`;
  contract `list`. `TaskFiles` with `dir: "src"` (contract `args:…#src`, `list#src`) holds `a.go`.
  `dir: "escape"` and `dir: ".git"` answer `E_BAD_REQUEST`. `TaskFilesStatus` marks `README.md`, not
  `base.txt` (moved from the old listing assert); contract `args:AdeTaskService.TaskFilesStatus`,
  `status`. `TaskFileRead` of `.git/config` answers `E_BAD_REQUEST`. Existing read, search, reveal,
  editor and archive checks stay; the `git grep` cross-check of search hits stays valid (every tracked
  hit is on disk).
- `TestTaskFilesEnv` (rewritten): same fixture plus `self -> .` symlink and `needle` written into
  `node_modules/pkg/.env` and `debug.log`, and into `.git/description`. Root listing holds `.env`,
  `.env.local`, `.env.example`, `.gitignore`, `debug.log`, `node_modules` (dir), `svc` (dir), `self`
  (file), never `.git`; contract `list#env`. `TaskFilesFind` `ENV` returns `.env`, `.env.local`,
  `.env.example`, `svc/.env`, `node_modules/pkg/.env`, no `.git` path, no duplicate through `self`;
  contract `args:AdeTaskService.TaskFilesFind`, `find`. Search `needle` hits exactly `.env:1`,
  `node_modules/pkg/.env:1`, `debug.log:1` (no `.git`, finishes despite `self`). Read of `.env` found.
- `TestTaskFilesMainWorktree`: oracle switches to disk names; contract `list#main` keeps its key.
- No unit test: `ListDir`, `Find` and the skip flag are short single-rule code; the loop and `.git` cases
  are covered end to end above.

Frontend (same contract keys, served by args):

- `support/adeV2.ts` `taskFilesControl`: snapshots `{channel: adeTaskFiles, args: {branchId, dir: ''},
  response: list}` and `dir: 'src'` → `list#src`, plus `adeTaskFilesStatus` → `status` and
  `adeTaskFilesFind` → `find`. `mockRuntime.ts`, `ipcChannels.ts`: the two new channels.
- `ade-v2-task-files.spec.ts`: "contract: the tree lists…" asserts root rows equal `list` names, `src`
  collapsed, opening `src` sends `{branchId, dir: 'src'}` and shows `src/a.go`; Refresh refetches both.
  Name filter test serves `find` and asserts rows equal the found paths plus ancestors and the call args
  equal `args:AdeTaskService.TaskFilesFind`. `.env` test serves `list#env`: `.env`, `node_modules`,
  `debug.log` rows visible, no `.git` row. A badge test: `README.md` row carries the `status` glyph.
  Main worktree, refusal and branch-switch tests move to the new args shape.
- `list-keyboard.spec.ts`: its `FILES` fixture becomes per-folder responses.
- Visual `ade-task-files.spec.ts`: `list#main` plus status; snapshots regenerate in PR CI.

## 8. Checks

`go test` for `internal/fileservice`, `codeworkspace`, `ade`, `flows/adeflow`; `go vet`;
`bun run lint:go`; `bun run lint`; `bun run lint:rules` (G8 must stay green: no direct `os` calls
outside tests); `bun run typecheck`; `bun run lint:dup`; the touched UI specs. Real `claude` tests: not
needed.

## 9. lint:dup pitfalls

- `Find` and `Search` share `walkTree`; never two walk loops.
- `BeginSearch` and `BeginFind` share `begin`.
- Bridge `TaskFiles`, `TaskFilesStatus`, `TaskFilesFind`: one helper for validate, call, map.
- Flow tests: one `diskNames(t, dir)` helper for `TestTaskFiles`, `TestTaskFilesEnv`,
  `TestTaskFilesMainWorktree`; reuse `writeIn`, `waitSearchDone`, `taskSearchHits`.
- UI: one snapshot builder for per-folder listing responses in `support/adeV2.ts`, used by
  `list-keyboard.spec.ts` too.

## 10. Risks

- Search is slower on worktrees with large ignored trees (now read). Streamed, cancellable, capped by
  matches; documented as a known open item.
- Find on every debounced keystroke walks the whole tree (no file reads). Older finds are cancelled; a
  find past the cap shows the truncated alert.
- A folder deleted outside the app while open lists empty until its parent refreshes.
- Search hits now include files the tree shows only after opening ignored folders; same paths, the
  viewer opens them directly.
- Docs shot `space-files-window` changes (new rows such as `node_modules`); regenerated with the site
  shots, not here.
