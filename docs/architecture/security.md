# Renderer security

Renderer security surface under WKWebView.

## Renderer security surface

**This section is much shorter than it was, and that is the finding, not an omission.** Most of what
P46 hardened were default-on Electron/Chromium capabilities. Under Wails the webview is a native
WKWebView, not a bundled Chromium, so most of those switches have **no subject at all** —
nothing to turn off, since the thing was never on. A smaller number have **no analogue**:
Wails exposes no equivalent, and the guarantee is genuinely weaker than it was. Those are listed as
losses below rather than papered over.

Repo-root `internal/shell/security.go` is the one module owning what remains. `Harden()` returns the
posture, and `window.go`'s `Options` is its single caller. It does four things: deny every
permission except clipboard reads, set `JavaScriptCanOpenWindowsAutomatically` false, leave
`EnableFileDrop` false, and leave `OpenInspectorOnStartup` false.

| P46 control | Status under Wails |
|---|---|
| `contextIsolation` / `sandbox` / `nodeIntegration: false` | **No subject, strictly better.** There is no Node in the webview to isolate it from, and no `contextBridge`/`window.kira` surface at all — the renderer reaches Go only through generated bindings and the `engine` stream. |
| DevTools in a packaged build | **Ports, by a different mechanism.** It is a Go build tag rather than a runtime option: `-tags production`, already set by `apps/kira-space/build/darwin/Taskfile.yml`. |
| Every Chromium permission except the clipboard | **Set; on macOS and Linux only camera and microphone are enforced.** `WebviewWindowOptions.Permissions` exists and is populated (microphone/camera/geolocation/notifications denied, `PermissionClipboardRead` allowed). Wails v3.1.0's `permissions_darwin.go` consults it for `getUserMedia` only (`resolveMediaCapturePermission`: a denied microphone or camera is refused instead of prompting); geolocation, notifications and clipboard are not consulted there (`permissions_linux.go` likewise covers media capture only). On macOS the real clipboard answer is WebKit's own user-gesture heuristics. |
| `window.open` deny | **Partial.** `MacWebviewPreferences.JavaScriptCanOpenWindowsAutomatically` is false, which denies JS-initiated windows; there is no per-request handler (no `WKUIDelegate createWebViewWithConfiguration:`). Still zero `window.open`, zero `target="_blank"` and zero `<a href>` in `apps/kira-space/frontend/src/studio`/`packages/shared`, and file pickers remain native dialogs via `FilesService`, not popups. |
| Navigation lock to the base URL | **No analogue — a real loss, already known.** There is no navigation-policy delegate on darwin at all (`webview_window_darwin.m` has no `decidePolicy`). This is weaker than the Electron `will-frame-navigate` guard plus fuses it replaces, and is recorded as a loss rather than mitigated. |
| `webviewTag: false` | **No subject.** |
| The spellchecker | **No analogue in the shell** — Wails exposes no spellcheck control. The mitigation moved into the renderer instead: `spellcheck="false"` on the field itself. The reason is unchanged: the connection dialog's password field becomes plain `type="text"` once the eye toggle reveals it. |
| WebGL off | **No subject.** |
| The seven `disable-*` Chromium switches | **No subject.** |
| `grantFileProtocolExtraPrivileges` | **No subject, and the whole class with it.** Assets are no longer served over `file://` — `apps/kira-space/main.go` embeds `frontend/dist` and serves it through a plain Go `http.Handler` (`AssetOptions.Handler`), so the `file://`-module-CORS trap that made this fuse mandatory does not exist. |
| The three Electron fuses (`runAsNode` and friends) | **No subject.** There is no Electron binary to re-run as Node. |

**As of P100, the next paragraph describes Kira Space's renderer, not Kira Studio's** —
`packages/git-ui` moved there in full, and `apps/kira-space/frontend` no longer depends on it at
all. As of P120, `LinkService`/`link.go` was Kira Space's own; Kira Studio's copy had no live
caller and was removed. P260 rebinds a Studio `LinkService` (`apps/kira-space/internal/bridge/link.go`)
for Docker exec terminal links, called from `apps/kira-space/frontend/src/studio/docker/context.ts`. The
`linkOpenExternal` wrapper lives in `apps/kira-space/frontend/src/bridge/index.ts`;
the git UI is its only caller (`repo/git/hostHandlers.ts:433`), binding Space's `bridge/link.go`.

**The `<a href>`/`window.open`/`target="_blank"` posture now extends to `packages/git-ui` too
(P74 §3, P79 batch B).** That package used to be outside the `window.open` deny row's own scope.
Every externally-openable link in the git UI is a `<button>` calling a host capability, never an
anchor: the PR surfaces (`CommitMeta.vue`, `RefsPopover.vue`/`StackList.vue` stack badges,
`refBadges.ts`'s SlickGrid formatter) go through `changeRequest.browserUrl`/`GitHostService.OpenChangeRequestURL`,
and a URL found inside a commit message body (`linkify.ts`) goes through a new generic
`link.openExternal`. Both are gated on `capabilities.openExternal`, and a surface renders a
plain `<span>` when the host does not report it (`CommitMeta.vue`'s own button/span split — P79
batch F closed the one PR icon that was missing the gate). `link.openExternal` is generic where
`changeRequest.openExternal` is not, per `internal/bridge/link.go`'s own reasoning: a change request URL is composed
server-side from data the app controls, while a commit-body URL **is** the untrusted content,
already visible to the renderer as linkified text — so the only check left is the URL's own shape.
`LinkService.OpenExternal` refuses anything that is not a well-formed `http`/`https` URL with a
non-empty host, before `Browser.OpenURL` ever sees it, and the git-ui host handlers do the
equivalent shape validation. The check for a change request URL is
`Registry.IsChangeRequestURL`: some registered provider accepts it (github: `github.com` plus any host `gh`'s own `Discovery` has authenticated
against) — shared by the composer and the validator, not two hand-rolled allowlists (P79 batch B; the
previous hardcoded literal broke GitHub Enterprise Server entirely, since the validator's allowlist
was not really an allowlist for a GHES host).

**Whether the `WKWebView` itself is configurable beyond this table — checked, and closed, at P22
(D5).** `MacWebviewPreferences` (`webview_window_options.go:773-796`) is Wails v3.1.0's
entire macOS webview surface — ten fields — and none is a compositing or
tiling knob; the `WKWebViewConfiguration` is built and `autorelease`d inside one cgo block
(`webview_window_darwin.go:139-197`) with no hook of any kind between "config allocated" and
"webview created" (the whole options file has exactly one func-typed field, `KeyBindings`).
`WindowsOptions` carries `EnabledFeatures`/`DisabledFeatures`/`AdditionalBrowserArgs` for WebView2;
`MacOptions` has only `ActivationPolicy` and terminate-on-last-window-closed — macOS is the one
platform with no engine-flags escape hatch. `NativeWindow()` reaches Wails' private ObjC
`WebviewWindow` subclass, whose `webView` ivar is castable, but there is nothing to set once you
have it: the coverage-rect/tile-pooling behaviour `git show 7d8a72ab4a5e:docs/WEBVIEW-SCROLL-MEMORY.md` §7 describes lives
in WebCore, below anything `WKWebView`/`WKWebViewConfiguration`/`WKPreferences` expose publicly.
Full citations: `docs/HISTORY.md (v1.1 P22)` §3 F8–F11. **A bounded SPI-header
grep on a real Mac (that plan's §6.2 C6) is still pending** — no macOS SDK is reachable from this
sandbox — and its result, whichever way it goes, does not change this disposition (F8–F10 close the
Wails half on their own). Re-check after any Wails version bump; P19's posture means this repo keeps
moving through betas.

**Autofill** is unchanged and still a renderer-side control: zero `<form>` elements means the engine
has no form owner to attach autofill heuristics to regardless, and the one free-text input that
actually sets the attribute — `packages/workbench/src/components/AutocompleteField.vue` (`TextField.vue`'s own
replacement, P104) — still opts out explicitly (`autocomplete: 'off'`) rather than relying on that.

**The clipboard allowlist is an allowlist, not a deny-all, because a deny-all breaks the app.**
Denying clipboard reads throws at `packages/workbench/src/behaviour/clipboard.ts`'s `copyText` (23 files
import it, plus the grid's own paste path). This reasoning still governs the `Permissions` map even
though that map is inert on macOS — it is the correct value, and the value that actually applies on
Linux.

**Deliberately left alone, each a decision rather than an oversight:**
- **Hardware acceleration** stays on. The grid's scroll budget (see Invariants, [`overview.md`](overview.md), and
  `docs/PERF.md` §1) depends on GPU compositing.
- **`window.confirm()` is gone.** `packages/workbench/src/state/confirmDialog.ts` ("Replaces
  `window.confirm()` for every destructive action") plus `ConfirmDialog.vue` now gate every
  destructive action (deleting a key, an S3 object, a message, a document, a connection) through
  the app's own in-page confirm store instead.

**What actually holds this**, so a revert is never silent: repo-root `internal/shell/security_test.go`
(the posture value) and `menu_test.go` (`TestBuildMenuAcceleratorsAllParse`, against the shared
`menutemplate.go` vocabulary — each app's own real menu content is `internal/appshell/menu.go` now,
P103 Part 3) — the successors to the deleted `tests/unit/security.spec.ts`/`menu.spec.ts`, whose
subjects moved to Go. No
Wails analogue of the old `tests/e2e/hardening.spec.ts` exists, and none was written: with the table
above reduced to "no subject" for most rows, nothing is left for such a spec to assert that
the Go test does not already cover. The macOS-only behaviours — WebKit's clipboard gesture
heuristics, and the absent navigation delegate — have no automated coverage on any platform this
repo's CI runs.

## File writes from the renderer

Three bound calls write a user-edited file (P861): `CodeWorkspaceService.WriteFile`, `OpenedFilesService.Write` and `AdeTaskService.TaskFileWrite`. `OpenedFilesService.Write` goes through a `fileservice` Service with `Existing`, `Refuse` and `PlainOnly`, so symlinks, special files and hard links are refused. `CodeWorkspaceService.WriteFile` and `AdeTaskService.TaskFileWrite` use `Policy{Root, Existing}` only: `Contain` keeps a resolved target inside the root (an in-root symlink to another in-root file is writable) and the atomic rename replaces a hard link instead of following it. All three then use the hash-guarded `codeworkspace.WriteFile`, so a stale base hash answers E_CONFLICT. `OpenedFilesService.Write` accepts only a path the window was handed (the opened-files allowlist). NUL text and a host task's worktree are refused. A `.git` folder is writable like any file (hooks and config run on the user's own git commands, and the user is already editing their own worktree), so a write there takes no confirmation; a `.git` that is a pointer file (a linked worktree) is read only (`ErrGitFile`). The renderer never sends a credential or a path outside these roots.
