# P858 findings: links, Jira, found links, artifacts, files window, disk changes, updates, repo config

Base commit: `e396794248a58288ed19846f22b5974f812e7ca7` (review scope: tree at base, slice P858).
Paths relative to `apps/kira-space/`.

Counts: 0 important, 3 moderate, 6 nit.

## P858-01 (moderate) Duplicate-link checks compare raw URLs; store normalizes

- `internal/ade/links.go:99`, `:294`, `:305` (`sameLinkURL`, `refuseTakenLink`); `internal/storage/repos/adeartifact.go` unique `(task_id,url)`.
- `sameLinkURL` trims only a trailing `/`. `CleanArtifactAs`/`normalizeArtifactURL` lowercases scheme and host and drops the fragment before the row is written.
- Scenario: task has stored PR link `https://github.com/o/r/pull/7`. User edits another stored row to `https://GitHub.com/o/r/pull/7#issuecomment-5`. `refuseTakenLink` passes, clean URL collides, `UpdateArtifact` (no conflict handling) hits the unique index. User sees a raw SQLite constraint error instead of "already linked". Same gap lets the host slot and a stored row hold one URL differing only by case or fragment.
- Fix: compare normalized forms (same normalizer the store uses) in `sameLinkURL`, or normalize `c.URL` once in classify before every check.

## P858-02 (moderate) Update pass overwrites concurrent mark-seen

- `internal/ade/updates.go:159` (snapshot `existing` read), `:199-211` (`it := old` upsert); `internal/storage/repos/trackeditems.go` `Apply` upserts `seen_json`, `seen_at`, `changed_at`.
- `pass` reads rows, then does slow IO (board build, host CR queries), then upserts rows built from the stale copy, including seen columns. `MarkTrackedSeen` (`:392`) takes no `runMu` and writes directly.
- Scenario: CR checks move pending to running while a pass is in flight; user opens task, `AdeTaskUpdates` calls mark-seen, row gets `seen_json=current`. Pass finishes, writes `old.SeenJSON` back, diff vs new snap shows concepts user already acknowledged. Dot reappears.
- Fix: in `Apply`, update seen columns only when `ch.Reset` (or new row); else upsert `current_json`, `observed_at`, and compute `changed_at` in SQL against the stored `seen_json`. Alternative: CAS on `seen_json = old.SeenJSON`, retry on miss.

## P858-03 (moderate) Frontend Jira parsing diverges from backend `ParseJiraRef`

- `frontend/src/ade/v2/jira.ts:4-14`, used by `frontend/src/ade/v2/AdeAddPopover.vue:98`; backend `internal/ade/jiraref.go`.
- `parseJira` matches `/[A-Z][A-Z0-9]+-\d+/` anywhere and accepts any `http(s)` URL as the Jira URL. Backend accepts only bare key, `/browse/KEY`, `/issues/KEY`, `selectedIssue=KEY`. `linkclassify.go` header says recognition lives in the backend only.
- Scenario: user pastes `fix PROJ-1, see PROJ-2` and gets `PROJ-1` silently. Pasting any URL with a key-shaped path segment (`https://ci.example.com/job/BUILD-42`) files a non-Jira URL as the task's Jira link.
- Fix: send raw text to backend (new-task path calls `ParseJiraRef`, or reuse `classifyLink`), drop `jira.ts`; show backend's error inline.

## P858-04 (nit) EditLink on a slot silently removes link when new text is already shown

- `internal/ade/links.go:210-221`.
- Editing the jira or host slot to text that `fileLinkLocked` reports as `known` (already a stored row or other slot) still runs `clearSlotLocked`. Slot link disappears; result says `known`. Editing a stored row to a taken URL is refused via `refuseTakenLink` instead.
- Fix: on `res.Filed == linkFiledKnown` return `alreadyLinked` without clearing, matching the stored-row path.

## P858-05 (nit) AddLink of an already stored URL overwrites that row

- `internal/ade/links.go:112-131`; `internal/storage/repos/adeartifact.go` `UpsertArtifact` `ON CONFLICT (task_id,url) DO UPDATE` kind/title/ref/session.
- Known-check matches only `Kind`+`Ref`. A URL already stored with different kind/ref (agent row, different title) falls through, upsert replaces its title/kind but keeps `source`, returns `Filed: stored`, records an "added" history entry.
- Scenario: agent filed `https://x/doc` titled "Design v2"; user pastes same URL, title becomes auto title, history shows a new add.
- Fix: before storing, look up normalized URL among task's stored rows; return `known`.

## P858-06 (nit) Found-links source loads every handover on each artifacts fetch

- `internal/ade/foundlinks.go:28`.
- `Handovers(taskID)` reads all rows with bodies; result then truncated to `maxFoundRows` (200). Artifacts query refetches on every board push touching the task (`ade/queries.ts` `invalidateTaskFamily`), so long-lived tasks pay O(all handovers) per push.
- Fix: `HandoverPage(taskID, "", maxFoundRows)` or a bounded query.

## P858-07 (nit) Board-triggered update pass forces full board rebuild

- `internal/ade/updates.go:240` (`branchObservations` calls `w.b.Board(ctx)`).
- Pass runs after `boardChanged`, past MinGap; 2s fresh snapshot usually expired, so pass rebuilds the board that the push just built.
- Fix: use `boardLatest` when its generation matches current, as `artifactFacts` does.

## P858-08 (nit) Mark-seen acknowledges server state user never saw

- `internal/ade/updates.go:392`; `trackeditems.go` `MarkSeen` sets `seen_json=current_json`.
- Client sends keys only. A change landing between the client's last fetch and the click is marked seen without render.
- Fix: client sends `observedAt` (or snapshot hash) it rendered; `MarkSeen` adds `AND observed_at <= ?`.

## P858-09 (nit) AddFolder persists row before import; import error leaves folder half-added

- `internal/ade/repoconfig.go:181-187`.
- `RepoConfig.AddFolder` commits before `importFolder`. Import error returns early: no watch start, no `notifyRepos`. Folder exists in config but not shown/watched until restart or retry.
- Fix: import first then persist, or on error still notify and start watch (scan retries), or roll back the row.

## Handoff

None. `internal/bridge/openedfiles.go:79` `Read` serves any absolute clean path with a supported extension, unbound to paths delivered to the window. Renderer is trusted (CSP `default-src 'self'`, no remote content, markdown `html:false`), so no finding; noted for whoever owns opened-files if renderer trust model changes.

## Coverage

- Links: `AddLink`, `EditLink`, `RemoveArtifact`, slot set/clear, `refuseTakenLink`, `parseLinkText`, `classifyLink`, `localLinkKind`, `hostCategory`, `isDocURL`, `linkface.go`; bridge `validateLinkText`, `validateAdeURL` (http(s) only, 2048 bytes), `validateAdeJira`.
- Jira: `jiraref.go`, frontend `jira.ts`, `AdeAddPopover.vue`. No `issuetracker`/acli package exists; Jira is local parsing only; G5 not applicable, no credential access found.
- Found links: `linkextract.go`, `foundlinks.go`, `acceptFoundURL`, `DismissFoundLink` (normalized, capped 500).
- Artifacts: `artifacts.go` fan-out, `mergeArtifacts`, `storeCleanLocked` cap, `artifacthost.go` confirm jobs, `CleanArtifactAs`, repo `adeartifact.go`; `hostlink.go` resolve (git attach part is P857).
- Files window: `fileswindow.go`, `taskfiles.go`, bridge `adetask_files.go`, `OpenFilesWindow` stale-key retry, `closeTaskWindows`, `codeworkspace.Registry`, fileservice containment, `gitsession` blame (`--` separator).
- Disk changes: `detailssubmit.go` `DiskChanges` (TryLock + generation cache), `useDetailsDisk.ts`, `AdeDetailsDiskBanner.vue`.
- Updates: `updates.go` watcher (MinGap, singleflight, `runMu`), `crObservations`, `TrackedUpdates`, `trackeditems.go`, frontend `updates/queries.ts`, `useTaskUpdates.ts`, `AdeTaskUpdates.vue`.
- Repo config: `repoconfig.go` cache and `RepoConfigChanged`, `AddFolder`, `importFolder`, `folderwatch.go`.
- Frontend: `links/useTaskLinks.ts`, `linkGroups.ts`, `AdeLinkStrip/Card/Add`, `files/useTaskFiles.ts`, `state/fileSearch.ts`, `AdeTaskFiles.vue`, `AdeTaskFilesWindow.vue`, `AdeFileViewer.vue`, `views/repo/markdownReading.ts`, `fileTreeModel.ts`, `AdeFileTree.vue`, `ade/queries.ts`.

Clean areas: URL scheme handling (`shell.OpenExternalURL` http(s) only; bridge validates URLs); link and markdown rendering (no raw HTML, links neutralised, CSP `img-src 'self' data:`); files-window path containment and blame arg separation; disk-changes locking (no lock held across IO by callers, TryLock skip); file tree performance (`markRaw`, debounced filter); files-window session release on unmount and branch change; GitHub `Claims` cache-only (no network on classify hot path).
