# P805 iter2 ledger, Stream E

- apps/kira-space/frontend/src/ade/v2/wire.ts budget: wire contract, one doc per field of each type.
- packages/workbench/src/components/AutocompleteField.vue budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/workbench/src/state/createTerminalsStore.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/workbench/src/components/TabStrip.vue budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/git-ui/src/components/FileTree.vue budget: remaining comments are one-line whys held at the W1 ceiling.
- apps/kira-space/frontend/src/ade/v2/queries.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/git-ui/src/state/review.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/theme/src/tokens.css:146 (40 words): palette recipe and editing point, state table of oklch values.
- packages/theme/src/tokens.css:190 (34 words): palette recipe and editing point, state table of oklch values.
- packages/workbench/src/editor/monacoTheme.ts:8 (38 words): upstream-bug workaround, WebKit colour canonicalisation rejected by Monaco.
- apps/kira-space/frontend/src/ade/v2/board/progress.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/git-ui/src/state/changeRequests.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/theme/src/tokens.css budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/git-ui/src/components/review/ReviewView.vue budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/git-ui/src/graph/layoutStore.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/git-ui/src/graph/rowSvg.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/workbench/src/terminal/terminalRenderer.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/workbench/src/testing/ui/mockRuntime.ts budget: remaining comments are one-line whys held at the W1 ceiling.
- packages/git-ui/src/graph/layoutClient.ts:1 (41 words): upstream-bug workaround, extension webview module Worker SecurityError fallback.
- packages/workbench/src/state/createOpLogStore.ts:100 (36 words): multi-step invariant, subscribe-before-snapshot buffer replay.
- packages/workbench/src/testing/unit/wailsRuntime.ts:4 (56 words): upstream-bug workaround, Bun mock.module and TypeScript module-path limits.
- packages/workbench/src/editor/monacoEntry.ts:58 (36 words): upstream-bug workaround, shared TS/JS tokenizer lacks decorators.
- packages/git-ui/src/state/viewState.ts:1 (47 words): persisted state format, what survives and what never persists.
- packages/workbench/src/editor/monaco.ts:21 (37 words): upstream-bug workaround, Monaco overflow widget reparenting.
- packages/theme/src/base.css:27 (25 words): machine-read `Kept CSS:` comment, untouched.
- packages/theme/src/base.css:101 (26 words): machine-read `Kept CSS:` comment, untouched.
- packages/theme/src/base.css:115 (45 words): machine-read `Kept CSS:` comment, untouched.
- packages/theme/src/base.css budget: machine-read `Kept CSS:` comments stay untouched.
- packages/workbench/src/host.ts:110 (28 words): machine-read `biome-ignore` directive inside the group, untouched.
- packages/workbench/src/behaviour/asyncAction.ts:11 (46 words): API contract, three entry points of one write-state seam.
- packages/workbench/src/terminal/filePaths.ts:1 (50 words): grammar, accepted path positions and unsupported forms.
- packages/git-ui/src/graph/graphColumn.ts:69 (31 words): multi-step invariant, accessor re-reads and stale layout guard.
- packages/git-ui/src/theme/git.css:28 (27 words): machine-read `Kept CSS:` line plus the unlayered/position why in one group.
- packages/workbench/src/state/queryClient.ts:3 (66 words): state table, the two client profiles.
- packages/git-ui/src/vueComponentImports.spec.ts:1 (33 words): upstream-bug workaround, biome safe fix reintroduces the defect.
- packages/workbench/src/bridge/rpc.ts:4 (38 words): machine-read `biome-ignore` and `@ts-ignore` directives inside the group, untouched.
- apps/kira-space/frontend/src/ade/v2/stage/AdeHandoverPrompt.vue:16 (38 words): multi-step invariant, first-open data waits and no reseed.
- apps/kira-space/frontend/wails/runtime.js:1 (42 words): upstream-bug workaround, dev stand-in for the Wails runtime bundle.

- apps/kira-space/frontend/src/ade/v2/refetchGate.ts:3 (33 words): concurrency invariant, single-flight refetch with dirty follow-up.
- packages/workbench/src/components/SecretInput.vue:18 (44 words): security model, stored secret never received, reveal gated and re-masked.
- apps/kira-space/frontend/src/workbench/GitCredentialDialog.vue:21 (40 words): security model, credential lives only in one value, cleared as it answers.
- apps/kira-space/frontend/src/ade/v2/readSignals.ts:27 (33 words): state table, push kind to cache action.
- packages/theme/src/shadcn-bridge.css:1 (55 words): generated-file provenance and the alias rename rule check_alias enforces.

- packages/workbench/src/workbench.css:1 (55 words): upstream behaviour, Tailwind v4 `@source` scan roots and the two-root double compile.

## Cross-stream

## False positives

- packages/workbench/src/editor/monacoTheme.ts:79 type.yaml
- packages/workbench/src/editor/monacoTheme.ts:85 string.key.json
- packages/workbench/src/editor/monacoTheme.ts:85 string.value.json
- packages/workbench/src/terminal/filePaths.ts:143 c.go
- packages/git-ui/src/theme/git.css:29 slick.grid.css
- packages/git-ui/src/state/reviewFiles.spec.ts:21 a.ts
- packages/git-ui/src/state/reviewFiles.spec.ts:21 b.ts
