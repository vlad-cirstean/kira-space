# P961 requests to the owner (writer C)

One line each: need, wanted signature or dependency line, blocked slice. Append in the main checkout; the runner commits it. No stream
edits a manifest.

## Pre-approved third-party dependencies

Licences checked in the plan. The first user asks for the line.

| Crate | Licence | First user |
|---|---|---|
| `sqlformat` 0.5.1 | MIT or Apache-2.0 | B, console format |
| `tree-sitter` 0.27.3 | MIT | B, injected Mongo and Redis languages |
| `tree-sitter-sequel` 0.3.13 | MIT | B, only if `kira-editor` names the grammar itself |
| `similar` 2.7.0 | Apache-2.0 | B, diff |
| `lsp-types` 0.97.0 | MIT | B, completion types |
| `alacritty_terminal` 0.26.0, `vte` | Apache-2.0, Apache-2.0 or MIT | C, terminal |

## Pre-approved workspace dependencies

Cargo denies an unused dependency, so a line lands with its first use. The first user asks for it, path entry in the workspace
`Cargo.toml` included.

| Crate | May depend on |
|---|---|
| `kira-studio` | `kira-core`, `kira-query`, `kira-backend` |
| `kira-git-state` | `kira-core`, `kira-query`, `kira-wire` |
| `kira-ade-state` | `kira-core` |
| `kira-grid`, `kira-graph` | `kira-core`, `kira-ui` |
| `kira-editor`, `kira-terminal` | `kira-core`, `kira-ui` |
| `kira-data` | `kira-studio`, `kira-grid`, `kira-editor`, `kira-ui` |
| `kira-shell` | `kira-studio`, `kira-ade-state`, `kira-terminal`, `kira-editor`, `kira-ui` |
| `kira-git` | `kira-git-state`, `kira-graph`, `kira-editor`, `kira-ui` |
| `kira-ade` | `kira-ade-state`, `kira-terminal`, `kira-grid`, `kira-ui` |
| `kira-connect` | `kira-studio`, `kira-editor`, `kira-ui` |

## Requests
- E: `kira-ade/Cargo.toml` deps `kira-ade-state`, `kira-ui`, `gpui`, `gpui-component`, `kira-i18n`, `kira-query`, `kira-wire`, `serde_json` (workspace, path entries included where missing). Blocks E2 views. Later, with first use: `kira-terminal` (E3).
- E: `kira-ade-state/Cargo.toml` dev-dependency `serde` (derive) for the shared twin cases; `serde_json` is already there. Blocks E4 Rust side only if the test needs derive; asked early.
- A: `kira-studio` deps (pre-approved, first use, blocks A1): `kira-core`, `kira-query`, `kira-backend`, `kira-i18n`, `async-channel`, `serde` (all `.workspace = true`); dev-deps `gpui` with `test-support`, `kira-backend` with `fake`.
- A: `kira-grid` deps (blocks A1): `kira-core`, `kira-ui`, `kira-i18n`; dev-dep `gpui` with `test-support`.
- A: `kira-data` deps (blocks A1): `gpui`, `kira-studio`, `kira-grid`, `kira-ui`, `kira-i18n`, `kira-query`, `kira-wire`, `serde`, `serde_json` (workspace path entries for `kira-studio`, `kira-grid`, `kira-editor` included).
- D, blocking D1/D2: `kira-git-state` deps `kira-core`, `kira-query`, `kira-wire`, `kira-backend`, `gpui`, `serde`, `serde_json`, `regex = "1"` (MIT or Apache-2.0, commit search; new workspace line), `async-channel`; dev-deps `gpui` (test-support), `kira-backend` (fake).
- D, blocking D3: `kira-graph` deps `gpui`, `kira-core`, `kira-ui`; `kira-git` adds deps `gpui`, `gpui-component`, `kira-git-state`, `kira-graph`, `kira-ui`, `kira-i18n`, `kira-query`, `kira-wire`, `serde`, `serde_json`, `async-channel`.
- D, blocks D2 wiring: a repo-release seam, since `kira-app/src/window.rs` hard-codes `NoRelease`: `Slice::repo_release(&self) -> Option<Rc<dyn RepoRelease>>` (kira-core slices.rs, gathered in `Contributions`), used by the window boot in place of `NoRelease`.
- F, blocking F1: manifest lines. `kira-connect`: `gpui`, `kira-studio`, `kira-ui`, `kira-query`, `kira-backend`, `kira-wire`, `kira-i18n`, `serde_json`. `kira-studio` (modules connections, tree): `kira-core`, `kira-query`, `kira-backend` (gpui, kira-wire, serde_json already there).
- F, blocking F2: manifest lines. `kira-shell` (settings, prompts, approvals, restore, operations): `gpui`, `kira-ui`, `kira-studio`, `kira-query`, `kira-backend`, `kira-wire`, `kira-i18n`, `serde`, `serde_json`. Feel free to land both lines in one owner commit.
- D: also `kira-i18n` in `kira-git-state` (in-progress and error texts).
- D: a natural string order in `kira-i18n` (web `Intl.Collator(undefined, {numeric: true, sensitivity: 'base'})`), wanted `kira_i18n::collate::natural_cmp(a: &str, b: &str) -> Ordering`; blocks worktree ordering (D2). Also add its `natural-sort` Rust pattern.
