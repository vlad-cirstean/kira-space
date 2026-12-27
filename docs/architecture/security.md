# Security surface

The app is native (GPUI): it holds no webview and renders no remote page. It reaches the Go sidecar
only over the frames on its stdin and stdout ([`gpui-backend.md`](gpui-backend.md)). The phone server
is described in [`mobile.md`](mobile.md).

## External links

- The app opens only `http` and `https` URLs (`kira-core/src/external.rs`, `is_web_url`).
- `LinkService.OpenExternal` refuses anything that is not a well-formed `http`/`https` URL with a
  non-empty host. A URL found in a commit message is untrusted content, so its shape is what is
  checked.
- A change request URL is composed server-side and checked with `Registry.IsChangeRequestURL`: some
  registered provider accepts it (github: `github.com` plus any host `gh` has authenticated against).

## File writes from the app

Three bound calls write a user-edited file (P861): `CodeWorkspaceService.WriteFile`, `OpenedFilesService.Write` and `AdeTaskService.TaskFileWrite`. `OpenedFilesService.Write` goes through a `fileservice` Service with `Existing`, `Refuse` and `PlainOnly`, so symlinks, special files and hard links are refused. `CodeWorkspaceService.WriteFile` and `AdeTaskService.TaskFileWrite` use `Policy{Root, Existing}` only: `Contain` keeps a resolved target inside the root (an in-root symlink to another in-root file is writable) and the atomic rename replaces a hard link instead of following it. All three then use the hash-guarded `codeworkspace.WriteFile`, so a stale base hash answers E_CONFLICT. `OpenedFilesService.Write` accepts only a path the window was handed (the opened-files allowlist). NUL text and a host task's worktree are refused. A `.git` folder is writable like any file (hooks and config run on the user's own git commands, and the user is already editing their own worktree), so a write there takes no confirmation; a `.git` that is a pointer file (a linked worktree) is read only (`ErrGitFile`). The app never sends a credential or a path outside these roots.
