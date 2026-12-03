# P804 ledger, Stream E

Comments kept over 2 lines, one entry each; line = first line at the commit that keeps it.

- apps/kira-space/frontend/wails/runtime.js:1 (4 lines): dev-server workaround, why a real file sits at the Wails URL and when it is used.
- apps/kira-space/frontend/src/ade/v2/refetchGate.ts:3 (5 lines): concurrency invariant, single-flight rules and why a running fetch is never cancelled.
- packages/git-ui/src/state/stash.ts:11 (7 lines): class doc, refresh and selection contract of the stash stack.
- packages/git-ui/src/state/viewState.ts:1 (5 lines): persistence contract, what is stored, version discard and what is never persisted.
- packages/git-ui/src/theme/readTokens.ts:3 (4 lines): upstream behaviour, why length tokens are measured through a probe.
- packages/git-ui/src/icons/setiFileIcon.ts:1 (4 lines): upstream icon-set choice and palette facts.
- packages/git-ui/src/components/FileTree.vue:435 (3 lines): biome-ignore directives, machine-read, untouched.
- packages/git-ui/src/graph/layoutClient.ts:1 (7 lines): module doc, copy-not-transfer reasoning and the Worker fallback workaround.
- packages/git-ui/src/graph/rowSvg.ts:48 (5 lines): segment shape table, three row cases of the path fragment.
- packages/git-ui/src/theme/git.css:28 (3 lines): Kept CSS marker plus its reason, machine-read, untouched.
- packages/workbench/src/components/SettingsShell.vue:17 (4 lines): component contract, draft, validity, always-mounted panes and patch shape.
- packages/workbench/src/testing/unit/wailsRuntime.ts:4 (4 lines): upstream bun mock.module workaround and why it is a single registration.
- packages/workbench/src/testing/unit/fakeSocket.ts:1 (3 lines): upstream Wails Stream behaviour the fake must mirror, and its state table.
- packages/git-ui/src/state/packedStream.ts:29 (5 lines): class contract, staged-restart protocol and why generation exists.
- packages/git-ui/src/graph/layout.worker.ts:1 (4 lines): upstream tooling workaround, why the worker is typed against a local scope, plus the frontier-threading invariant.
- packages/workbench/src/testing/ui/perfProbe.ts:4 (3 lines): why probes assert nothing, macOS RSS gap and the retired footprint reader's commit.
- packages/workbench/src/testing/ui/server.ts:5 (4 lines): `//go:embed` directive text, machine-read, untouched.
- packages/workbench/src/approvals/registry.ts:47 (5 lines): approval kind contract, which field draws which part of the card.
- packages/workbench/src/state/queryClient.ts:3 (10 lines): query-key convention, desktop and remote profiles, gcTime rule.
- packages/workbench/src/lib/window.ts:1 (5 lines): window key contract and why the fallback must not touch `location`.
- packages/workbench/src/bridge/rpc.ts:4 (4 lines): ts-ignore and biome-ignore directives, machine-read, untouched.
- packages/workbench/src/config/ConfigSecretsSection.vue:35 (3 lines): security model, a secret value goes in once and is never shown or returned.
- packages/workbench/src/editor/edDecorations.css:1 (4 lines): upstream Monaco cascade-order workaround and the specificity it forces.
- packages/workbench/src/editor/monarch/decorators.ts:4 (4 lines): upstream Monarch grammar gap and the shared-tokenizer reason for cloning.
- packages/workbench/src/prompt/TextPromptDialog.vue:13 (3 lines): why this is not shadcn-vue's Dialog, the portal versus Popover dismiss-layer requirement.
- packages/workbench/src/host.ts:112 (3 lines): biome-ignore directive, machine-read, untouched.
- packages/workbench/src/workbench.css:1 (6 lines): upstream Tailwind v4 content-scan limit, why this file is imported into base.css's root and why only once.
- packages/workbench/src/terminal/filePaths.ts:1 (7 lines): path grammar the parser accepts and what it does not support.
- packages/theme/src/components/AttributeTooltip.vue:11 (4 lines): why SlickGrid header cells need a hand-driven TooltipRoot and where timing still comes from.
- packages/theme/src/base.css:27 (3 lines): Kept CSS marker plus its reason, machine-read, untouched.
- packages/theme/src/base.css:36 (3 lines): upstream WebKit scrollbar repaint workaround.
- packages/theme/src/tokens.css:147 (5 lines): identity palette recipe, gamut-clamping reason and the unit guard.
- packages/theme/src/tokens.css:192 (4 lines): task status palette recipe values and the unit guard.
- packages/theme/src/base.css:116 (4 lines): Kept CSS marker plus the rendered-prose layer reason, machine-read, untouched.
- packages/theme/src/shadcn-bridge.css:1 (4 lines): provenance and alias-rename rule for shadcn re-pulls.

## Cross-stream
