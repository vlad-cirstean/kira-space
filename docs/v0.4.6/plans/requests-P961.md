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
