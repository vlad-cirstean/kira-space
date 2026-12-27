# Kira Space

[![PR](https://github.com/vlad-cirstean/kira-space/actions/workflows/pr.yml/badge.svg)](https://github.com/vlad-cirstean/kira-space/actions/workflows/pr.yml)

Native macOS workbench: git client, code workspace, coding agents, terminal, phone
view, plus the database (Studio), Api and Docker modules. GPUI (Rust) over a Go backend. Modes:
Agents, Automations, Studio, Api, Docker, Git. Replaces the former Kira Studio
app.

[Presentation page](https://vlad-cirstean.github.io/kira-space/) and
[screenshots](../../README.md#screenshots). Root [`README.md`](../../README.md) covers the Studio,
Api, Docker and Studio MCP features.

## Status

- Beta. Kira Studio is merged into this app. Studio code lives in the `kira-studio` crate and the
  `studio*` Go packages.
- macOS 26+, Apple Silicon (`arm64`) only. Dark mode only.
- Packaged build is ad-hoc signed, not notarized. First launch after an install may show one
  keychain prompt; **Always Allow** answers it for that build.
- One data home, `~/.kira-space/`.

## Code workspace features

- **Repository import** — import a git repository; it opens as its own independent workspace,
  with its own isolated tab set.
- **Project tree and file viewer** — every tracked/untracked-but-not-ignored file, opened
  read-only in the code view; refreshes on workspace open and on an explicit Refresh, not live.
- **Diff tabs** — worktree-vs-HEAD diffs in the diff view.
- **Search** — in-file via the code view's find; repository-wide in Go, with streamed results
  and no `ripgrep` subprocess.
- **Git graph** — the commit graph, mounted
  as each workspace's pinned first tab, with the code-review layer (inline AI-review gutter icons,
  PR-review threads) alongside it.
- **Inline git blame** — a per-line annotation over the file viewer, toggled by an Appearance
  setting. The status bar also shows the cursor line's author, relative date and commit summary
  regardless of that setting, and clicking it reveals the commit in the graph tab. A file tab
  pinned to a historical revision shows no blame at all — blame only ever reflects the working
  tree.
- **Markdown reading view** — a rendered-Markdown toggle beside the raw view, per tab.

## Agents, terminal and phone

- **Agents** — a task planner with workflows, runs and interactive agent sessions. Claude Code or
  OpenCode, picked per launch, per step or in Settings. One shared context and settings file for every
  agent (`~/.kira-space/config/agent/`), secrets sealed in the keychain layer. Import and export of each agent's
  user config. Hermetic launches on by default: agents skip your user config. Kira writes your agent
  config only on Export.
  A task picks its base branch (the repo's main, any branch, or another planner branch to stack on); a
  headless run rebases it when the base changes. **Review code** opens the per-branch review in one step
  (Cmd/Ctrl+Shift+R). A workflow step declares its results and routes each to the next step, an earlier
  step (a bounded loop), the end of the stage or a stop; a graph editor draws and edits the routes.
  A desktop notification fires when a session finishes or needs input, or a headless run ends. The status
  bar shows Claude Code's 5-hour and weekly usage for the sessions Kira starts.
- **Runs** — scripts grouped in collections, each run in its own folder with a status and result,
  plus terminals. A smart script is a prompt run by headless Claude Code with typed parameters and a tool
  allowlist; run it on a task or branch from Agents (in the task worktree if you choose), as a workflow
  step, or on a cron schedule that asks you to confirm each due run. Secret params keep saved values.
  Smart scripts run on Claude Code.
- **Phone view** — Settings > Mobile access serves the Agents board to a phone. It uses plain HTTP and
  is meant for a trusted home network only: you pair by QR code and approve the code on the desktop,
  device tokens expire after 30 days, and traffic is not encrypted.

## Git features

The git backend runs inside this app — spawn discipline, porcelain parsing, the paged log walk,
pre-flight hazard analysis, every write — and serves this window's own native workspace (a pinned
native graph tab and a native code-review layer, both described under Code workspace above).

The native surface performs fetch/pull/push/force-push, stash and worktree
operations, with a native credential prompt for HTTPS remotes. Conflicts are resolved in your own
external editor or terminal.

- **Commit graph** — a virtualized, lane-drawn log over the whole ref set, paged and streamed from
  the backend as binary FlatBuffers chunks; per-lane ref badges, a checked-out-HEAD indicator, and
  in-graph search.
- **Commit detail and diffs** — file tree, per-file and whole-commit diffs, blob reads, and a
  line-mapped **Go to file** that works on historical content not checked out on disk. Opening a
  commit's changes opens **every** changed file as one replaceable preview cohort rather than a
  dozen permanent tabs — a cohort tab promotes to permanent on the same double-click convention the
  file tree already uses.
- **Refs and checkout** — branches and tags (create/rename/delete, local and remote), checkout;
  the head bar names a merge or rebase left mid-flight.
- **Pre-flight, computed in Go** — every hazardous operation is classified server-side before it
  runs (uncommitted work, a detached `HEAD`, a protected branch) and the verdict
  crosses as data, so the editor never re-derives it.
- **Remote operations** — fetch, push, force-with-lease, a decomposed pull with a strategy picker,
  background auto-fetch, and real cancellation. A credential prompt opens in this app's
  window, through an askpass broker that fails rather than hangs.
- **Stash** — the full stack (push/apply/pop/drop/branch-from-stash), plus branch-scoped extras: auto-stash on checkout tagged with the branch it came
  from and cross-branch apply.
- **Branch review** — a base resolver and a ranged walk, with **incremental review state**: what
  you last reviewed is kept per file as a compressed content snapshot, not just a commit sha, so a
  rebase, squash or amend still diffs correctly. The file tree's mark-reviewed control is a real checkbox: a partially-reviewed file shows
  an indeterminate state, and a fully-reviewed file's row tint clears. A flat list of file/line
  **AI review comments** exports as plain text to paste into a chat — deliberately a copy-paste
  workflow, not a live integration.
- **Search** — a cancellable server-side `git log` tail scan paired with a scan of already-loaded
  rows.
- **Worktrees** — `git worktree` create/list/switch/remove with an optional
  per-repository prepare script you approve once. **Create worktree** is also offered from the row context menu on a branch, a remote
  branch and a commit row, seeded from that row — the same create machinery the worktree list
  already used.
- **One tabbed picker for refs and working state** — branches, tags, stashes and worktrees
  fold into four tabs behind one filter box, with a live per-tab match count (so a query typed on
  one tab still hints a match on another), HEAD and any branch checked out in another worktree
  pinned to the top, the rest ranked by recency, a per-list "Show more" step, and
  arrow-key/Home/End/Enter roaming from the filter box down into the rows.
- **Code host change request links** (pull or merge requests) — resolved **per commit**, not per
  branch tip, so the indicator shows on a commit in the middle of a branch's history or in a
  detached `HEAD`, not only on a checked-out tip. A provider-neutral host layer picks the provider
  per repository (setting `Show status from`: detect from remote, off, or a provider). GitHub is
  the one provider shipped. Its authentication is delegated entirely to the `gh` CLI already on
  your machine: this app never holds a token, and never reads `gh`'s own stored credential. A
  commit's change request renders **inline in the detail panel** with its open/closed/merged
  state, and the link opens in the OS browser — never an embedded webview and never a real
  `<a href>`. **GitHub Enterprise hosts work** too: the host check accepts `github.com` plus any
  host the `gh` CLI has itself authenticated against.
Two limits worth knowing up front:

- **Git 2.38 or newer is required** — `git merge-tree --write-tree`, which conflict prediction
  needs. Below that the Git module shows a blocked state rather than degrading silently.

## Requirements

- macOS 26 or later, Apple Silicon (`arm64`).
- [Git](https://git-scm.com) 2.38 or newer on `PATH`.
- Optional: authenticated `claude` CLI for Agents and smart scripts; `opencode` for Agents.
- Optional: [GitHub CLI](https://cli.github.com) (`gh`), logged in, for PR links. Without it the
  PR indicator stays blank.
- Optional: Docker-compatible daemon for the Docker module and database tests.
- Toolchain (Go, Bun, Rust, Xcode command-line tools): see root
  [`README.md`](../../README.md) Requirements. One `bun install` or `bun run setup` covers
  everything.

## Install

```sh
curl -fsSL https://raw.githubusercontent.com/vlad-cirstean/kira-space/main/scripts/install.sh | sh
```

Downloads the latest release's ad-hoc signed disk image, moves the app into `/Applications`, opens
it with no Gatekeeper prompt. Moves an installed Kira Studio to the Trash; first launch folds the old Studio home into `~/.kira-space/`.
The app checks for newer releases and offers to install.

Build from source:

```sh
git clone <repo-url>
cd kira-space
bun run package
```

Output: `apps/kira-space/bin/Kira Space.app` and `apps/kira-space/bin/Kira Space.dmg`. A local build
skips the installer, so clear quarantine on first launch (right-click Open, or):

```sh
xattr -dr com.apple.quarantine "apps/kira-space/bin/Kira Space.app"
```

See [`docs/PACKAGING.md`](../../docs/PACKAGING.md) for bundle layout and the verification checklist.

## Development

```sh
bun run dev   # from the repo root: installs deps, builds kira-backend and the app, runs it
```

Run from the repo root. Shared scripts (`setup`, `lint`, `typecheck`, `test:go`) are in the root
[`README.md`](../../README.md) Development section.

| Script | What it does |
|---|---|
| `bun run dev` | `scripts/dev.sh`: debug build of phone bundle, GPUI app and backend, then run; no hot reload |
| `bun run build` | Phone bundle (`build:mobile`) |
| `bun run typecheck:web` | `frontend/src`, `.vue` files included (`vue-tsc`) |
| `bun run typecheck:mobile` | `frontend/mobile` (`vue-tsc`) |
| `bun run typecheck:tests` | `tests/` tiers and Playwright configs (`tsgo`) |
| `bun run typecheck:unit` | `tests/unit`, `tests/twins` (`tsgo`) |
| `bun run typecheck:gpui` | GPUI UI specs (`tsgo`) |
| `bun run test:ui` | UI specs that drive the GPUI app |
| `bun run test:ui:mobile` | Phone bundle on an iOS (WebKit) profile, plus one Chromium project |
| `bun run test:flows` | Go flow tests on a temp home (`test:flows:complete` adds slow permutations) |
| `bun run test:claude` | Opt-in: real `claude` CLI, spends tokens |
| `bun run test:claude:db` | Opt-in: Studio MCP, exec, proof and smart-script rows |
| `bun run test:visual` | GPUI look against the committed baselines |
| `bun run package` | `.app` and `.dmg`, ad-hoc signed: `apps/kira-space/bin/Kira Space.{app,dmg}` |

`bun run test:unit`, `bun run test:go` and unscoped `bun run typecheck` cover the whole workspace.

**App data:** `kira.db`, `logs/`, `review.db`, connections, Api collections and runs under
`~/.kira-space/` (`KIRA_SPACE_HOME`). The home has one lock; two instances on different homes never contend.

## Tests

Suites under `apps/kira-space/tests/`: `unit/`, `twins/`, `ui/`, `ipc/`, `mobile/`, `visual/`,
`screenshots/`, opt-in `perf/`, shared `contract/` fixtures. GPUI specs that drive one crate or the
whole app are under `apps/kira-space-gpui/specs/`. Opt-in real-`claude` Go module: `tests/claude/`.
Go suite under `apps/kira-space/`, flow tier included (`test:flows`). `packages/db-fixtures/` is the
shared DB fixture corpus for the Studio module.

- `bun run test:unit`: plain TypeScript modules with fakes.
- `bun run test:ui`: UI specs against the GPUI app, and `bun run test:ui:mobile` for the phone.
- `bun run test:go`: Go suite (`go test ./...` from the repo root). Git packages build real
  repositories under `t.TempDir()` and skip without `git`. Perf probes sit behind
  `KIRA_GIT_PERF=1` and assert nothing.

## Architecture

A GPUI (Rust) app starts one Go sidecar, `kira-backend`, and talks to it in binary frames over
stdin and stdout. The sidecar does the git backend and every database driver. Vue 3 is used only by
the phone app.

```
apps/kira-space/internal         the Go side: git backend (gitclient, gitops, gitstore, gitrpc, gitsession, ...), the code workspace (codeworkspace), agents (ade), the phone server (mobileweb), wiring (appwire), flow tests (flowharness), the IPC bridge
apps/kira-space/cmd/kira-backend the sidecar
apps/kira-space/frontend/mobile  the phone app; frontend/src/ade/v2 holds the Vue code it shares
apps/kira-space-gpui             the desktop app: crates and UI specs
apps/kira-space/tests/contract   JSON fixtures shared by the Go flow tests and the UI specs
apps/kira-space/tests/claude     opt-in tests against the real `claude` CLI (own Go module)
internal                         repo-root Go shared by the app's packages: `shell`, `appevent`, `ipcerr`, `startupfail`, `appstorage`, `harness`, and more
packages/workbench               shared Vue code and UI test harnesses
packages/git-ipc                 the git contract, RPC/codec/validation, the stream channel, the FlatBuffers schema
packages/theme                   shared design tokens/CSS, i18n catalog, shadcn-vue `components/ui/*` sets
```

See [`docs/architecture/git.md`](../../docs/architecture/git.md) for the full
current-state breakdown, and [`docs/HISTORY.md`](../../docs/HISTORY.md) for finished chapters.

## Not shipped

See the root [`README.md`](../../README.md) "Not shipped" section.

## Upgrading

The VS Code extension (`vladcirstean.kira-space-vscode`) was removed in v2.2. If you installed it, run
`code --uninstall-extension vladcirstean.kira-space-vscode`.

## License

[MIT](../../LICENSE)
