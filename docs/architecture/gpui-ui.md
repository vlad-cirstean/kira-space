# GPUI app

The desktop app (`apps/kira-space-gpui`): Rust crates over the Go backend as a sidecar (`gpui-backend.md`).

## Crates

Each member declares `[package.metadata.kira] layer`. [`scripts/checks/crates.ts`](../../scripts/checks/crates.ts)
(`lint:crates`) enforces:

- Layers, in order: `wire`, `backend`, `query`, `i18n`, `ui`, `core`, `widget`, `slice`, `app`, `test`, `poc`.
- A slice never depends on a slice.
- A `ui`, `widget` or `slice` crate depends on `kira-backend` in tests only: views go through queries.
- `query` never depends on `ui`. `core` never depends on `widget` or `slice`. `i18n` depends on no crate of this repo.
- Only a `test` crate or a dev-dependency turns on a `test-support` feature.
- Only `kira-backend` names the sidecar, and `kira-app/src/start.rs`, which starts it.

| Crate | Layer | Owns |
|---|---|---|
| `kira-wire` | wire | Types shared with Go, generated |
| `kira-css` | wire | Reads of `tokens.css` for build scripts |
| `kira-backend` | backend | Sidecar protocol, the `Backend` trait, the child process |
| `kira-query` | query | Cached backend calls and the push events that renew them |
| `kira-i18n` | i18n | Translator, number, date and list formats; re-exports the catalog of `kira-messages` |
| `kira-messages` | base | Message catalog of `en.json`: one constant per key, one struct per backend text with placeholders |
| `kira-ui` | ui | Widgets, element marks, tokens |
| `kira-core` | core | Stores, behaviour, slice seam, window hosts |
| `kira-studio` | core | Connections, schema tree, SQL rules, engine stream and pages |
| `kira-git-state` | core | State of open repositories |
| `kira-ade-state` | core | Board, sessions and agents of the ADE |
| `kira-editor` | widget | Code editor and diff |
| `kira-grid` | widget | Data grid |
| `kira-graph` | widget | One row of the commit graph |
| `kira-markdown` | widget | Markdown with Mermaid diagrams |
| `kira-terminal` | widget | Terminal screen |
| `kira-review` | widget | File views shared by git and tasks |
| `kira-shell` | slice | Window chrome, settings, approvals, restore, operations |
| `kira-connect` | slice | Project tree and connection dialogs |
| `kira-data` | slice | Grid and SQL console views |
| `kira-git` | slice | Commit graph and git state views |
| `kira-ade` | slice | ADE board, plan, links, sessions |
| `kira-ade-task` | slice | One task: panel, files, review |
| `kira-review-window` | slice | Windows of one task branch |
| `kira-api` | slice | HTTP and gRPC requests, collections, environments |
| `kira-ops` | slice | Docker and automations |
| `kira-app` | app | Process start, windows, menu, OS events, slice list |
| `kira-testhost` | test | In-process host of the UI specs (`gpui-testing.md`) |
| `kira-gallery` | test | Widget gallery |
| `kira-bench` | test | Bench subjects in a real window |
| `harness` | poc | Test host helpers: theme, keystrokes, X input, mark values |

## Start

1. `kira-app/src/main.rs` picks the data directory and calls `Desktop::launch`. It starts the sidecar behind the relay.
   A failure shows a window with the message and exits with a code per cause.
2. `Desktop::boot` runs inside the GPUI loop: widgets, clock, fonts and theme, then stored UI state (`Persisted`).
3. `kira_app::start` installs the query client and event hub, the window registries, shortcuts, commands, the
   slices, their boot steps and the menu.
4. `boot` then watches OS events, runs backend host calls on the UI thread and watches for a lost backend.
5. Quit: `Persisted::flush`, then backend shutdown. A quit macOS starts (Dock, logout, shutdown) asks nothing.
   `FlushBarriers` do not run for it.

Windows open from backend host calls (`gpui-backend.md`).

## Slices

A slice is one area of the app behind the `Slice` trait (`kira-core/src/slices.rs`). Every hook except `name` has an
empty default.

| Hooks | Give |
|---|---|
| `tab_kinds`, `tab_view`, `tab_header`, `tab_footer` | Its tab records and their views |
| `boot_steps` | Its steps of app start |
| `register_commands` | Command handlers and served `Actions` of one window |
| `modules`, `title_bar`, `bottom_panel`, `status_items`, `settings_panes` | Parts of the workbench frame and dialogs |
| `approval_kinds`, `prompts` | Approval cards and routed prompt dialogs |
| `window_hosts`, `window_content` | Layers over the frame; the body of a window that is not the main one |
| `palette_commands`, `repo_release` | Palette entries; what a closed repository frees |

`Contributions` collects what one slice adds and another draws. `Actions` (`kira-core/src/actions.rs`) is how one
slice asks another: a typed request, served per window from `register_commands`, run by any view of that window.

To add a slice:

1. Add a crate under `crates/` with `layer = "slice"`, and list it in `[workspace.dependencies]`.
2. Implement `Slice`, only the hooks it needs.
3. List it in `kira-app/src/slices.rs`.
4. For a request from another slice, add an `Action` type in `kira-core` and serve it.
5. Run `bun run lint:crates`.

## State

Seams and their owners: `primitives.md`.

- App-wide store: `Shared<T>`, one entity of a type for the app's life.
- One entity per window and type: `PerWindow<T>`, dropped with the window.
- A window's mode, layout, tabs and workspace: `WindowStores`, built once by `WindowBoot`.
- UI state kept across runs: `Persisted`.
- Backend reads: `kira-query`. A view never sees `Backend` or the cache library.
- Writes that must keep order per id: `OrderedWrites`.

## Layers

Everything over the page is a `float` (`kira-ui/src/overlay/float.rs`): drawing order, place, backdrop, outside press,
Escape and its place in the window's `LayerStack`. Rules every kind follows:

1. One press or one Escape dismisses the top layer only. A window has one stack.
2. Escape and an outside press do the same thing.
3. Left, right and middle presses dismiss.
4. Typed text is never lost silently: a popover states its `Draft` (`Asks` puts the discard question first).
5. Focus goes back to what opened the layer, unless the press or the host put it elsewhere.
6. A press on the button that opened a popover closes it and does not reopen it.
7. Opening a layer hides tooltips and hover cards under it.

Two press policies. A popover, picker or list lets the press through (`Press::Through`): one click closes it and acts on
what is under it. A menu, dialog or sheet swallows it (`Press::Swallow`). A dialog with unsaved input stays on a press
on its scrim.

A dialog, prompt included, that no host holds a slot for joins the stack by itself. A popover, menu or list that was
open before such a dialog draws under it.

`gpui-component` draws the popups of its select, date picker, input and editor lists. `float` must know when one is open
above a layer, so `patches/gpui-base/0006-deferred-popover-query.patch` makes `gpui-base`'s query public; the date field
and the editor hold `popup_token` while theirs is open.

## Pressed things

`kira-ui/src/controls/press.rs` owns press, hover, focus, cursor, disabled fade and role: a `Face` of a `FaceKind`.
Screens and widgets take it through a control or `press`, never by hand.

| State | Rule |
|---|---|
| Hover fill | `BG_INPUT`. A filled button keeps its variant's hover fill |
| Selected | chosen: `SELECT`; keyboard row of a popup list: `BG_INPUT`; active tab: `BG_ELEVATED` |
| Focus ring | always `FOCUS`, on every focusable control. A resize grip fills instead |
| Disabled | half alpha, no hover, no press |
| Cursor | arrow. Hand only on links, text cursor on editable values, resize and grab on grips |
| Keyboard | Enter and Space on key down, only when the element itself has focus |

Presses that stay outside the core, each a named entry of `scripts/checks/gpuiExceptions.ts`: grid and log selection on
press down, thumb and column drags, the window drag, and focus forwarding.

## Dependencies

Versions and features: [`Cargo.toml`](../../apps/kira-space-gpui/Cargo.toml). Every dependency is fully open source;
`bun run lint:licenses` reads `cargo metadata`.

Three crates are patched: `gpui`, `gpui-component` and `gpui-base`; `gpui`'s patch serves the test host alone. `apps/kira-space-gpui/patches/` holds one patch file per
concern, its commit message giving the reason and when to drop it; `scripts/patched-crates.sh` expands the published
crates with them and `[patch.crates-io]` points there. Drop the `[patch.crates-io]` entry once a release covers every
patch of a crate. `gpui`, `gpui-component`, `gpui-base` and `gpui-kit-assets` move together.

Declined:

| Need | Decision |
|---|---|
| HTTP, gRPC, curl import | Go sidecar runs them. No Rust client crate |
| Notifications, clipboard, open-file, drop, wake | `gpui` platform calls |
| Tray icon | Not used |
| Rich-text notes, native Mermaid editing | Markdown text, diagram source and "Open in browser" |
| `rust-i18n` | Serves `gpui-component` texts only. The catalog has plural forms it lacks |
| `cx-query-gpui` | 0.1 release, few users; `swr` covers the need |
