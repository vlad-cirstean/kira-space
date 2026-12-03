# P805 iter2 ledger, Stream G

- internal/flowtest/fakeagent/fakeagent.go:60 (35 words): grammar of the named behaviours.
- scripts/check-conventions.ts:2 (451 words): rule catalog N1-N22 with each guard's trigger and exception.
- scripts/releaseretention/main.go:1 (27 words): package doc with usage line.
- internal/fileservice/fileservice.go:1 (448 words): package doc, security model with eleven rules.
- internal/terminal/session.go:223 (40 words): ordered close protocol with its use-after-close constraint.
- internal/terminal/session.go:256 (39 words): multi-step invariant, bounded leak on a stuck shell.
- internal/terminal/session.go:328 (46 words): ordering invariant, why OnChange fires from remove.
- internal/terminal/bound.go:117 (50 words): security note, cwd check is not a trust boundary.
- packages/api-core/src/http/substitute.ts:51 (170 words): grammar of resolve, stage-2 and sanitize contracts.
- .github/workflows/release.yml:51 width: comment inside a run script; text is shell code.
- .github/workflows/release-retention.yml:97 width: comment inside a run script; text is shell code.
- internal/sqlitex/load.go:17 width: line holds a //go:embed directive mention the proof reads.
- internal/secrets/scope.go:3 (44 words): storage format, frozen scope strings.
- internal/startupfail/step.go:1 (88 words): package doc, boot-failure mechanism and security note.
- packages/api-core/src/http/raw/mergeHeaders.ts:4 (94 words): multi-step invariant, header merge algorithm.
- packages/db-fixtures/support/docker.ts:1 (26 words): setup recipe, three environment requirements.
- internal/harness/opencode/facts.go:115 (156 words): upstream-behaviour fact table, hermetic launch.
- packages/api-core/src/http/substitute.ts:49 (164 words): grammar of resolve, deferred and sanitize contracts.
- internal/fswatch/fswatch.go:41 (157 words): Watch contract, ordered event rules.
- internal/harness/claude/hermetic.go:8 (158 words): upstream-behaviour fact table, Claude launch sources.
- packages/workbench/src/testing/unit/wailsRuntime.ts:4 (143 words): upstream-bug workaround, mock.module ordering.
- internal/harness/opencode/facts.go:92 (159 words): upstream-behaviour fact table, user config.
- packages/api-core/src/http/raw/parse.ts:66 (154 words): grammar, raw request parse steps.
- scripts/check-class-conflicts.ts:2 (157 words): grammar, guard method and failure kinds.
- internal/shell/closeflush.go:55 (137 words): multi-step invariant, close flush with upstream workaround.
- apps/kira-space/tests/ui/studio/support/tooltip.ts:10 (135 words): upstream-bug workaround, reka tooltip hover.
- apps/kira-space/frontend/src/studio/views/shared/slick/kiraSlickGrid.ts:97 (140 words): upstream coupling, slickgrid bump checklist.
- apps/kira-space/internal/gitprepare/doc.go:1 (195 words): package doc, spawn guards and security model.
- internal/sqlitex/sqlitex.go:16 (131 words): measured pragma choices, upstream driver behaviour.
- apps/kira-space/tests/ui/studio/support/measure.ts:78 (130 words): measurement method, scheduling-wait rationale.
- packages/git-ui/src/graph/layoutClient.ts:1 (129 words): wire contract, copy versus transfer and worker fallback.
- apps/kira-space/frontend/src/studio/api/state/history.ts:8 (126 words): key format and observer enable invariant.
- apps/kira-space/internal/adapters/adapter.go:1 (123 words): package doc, adapter rule list.
- packages/api-core/src/http/curl/tokenize.ts:37 (112 words): grammar, tokenize steps.
- packages/shared/domain/collections.ts:12 (117 words): file format, mirror boundaries and parse point.
- apps/kira-space/internal/flowharness/harness.go:1 (94 words): package doc, real versus faked seams.
- packages/git-core/src/graph/lanes.spec.ts:20 (102 words): ASCII diagram scenario with paged patch case.
- packages/workbench/src/editor/monacoTheme.ts:7 (111 words): upstream-bug workaround, WebKit colour serialization.
- apps/kira-space/frontend/src/repo/git/viewStateStore.ts:1 (112 words): multi-step invariant, mount restore and eager-graph constraint.
- apps/kira-space/frontend/src/views/repo/language.ts:1 (111 words): file format, exceptions table.
- apps/kira-space/tests/unit/ade-v2-board-parity.spec.ts:33 (112 words): multi-step invariant, parity normalizations.
- packages/shared/domain/http.ts:110 (102 words): file format, Postman mapping rules.
- apps/kira-space/internal/adapters/errors.go:341 (113 words): security model, comment stripping and write detection.
- packages/git-core/src/graph/rowPlan.ts:352 (110 words): state table, parent link classes.
- apps/kira-space/frontend/src/views/repo/reviewDecorations.ts:1 (112 words): multi-step invariant, decoration coordinates.
- packages/workbench/src/behaviour/asyncAction.ts:11 (108 words): multi-step invariant, action composables.
- apps/kira-space/internal/githost/github/doc.go:1 (107 words): package doc, credential rule.
- internal/metrics/ticker.go:17 (105 words): measured decision, upstream process behaviour.
- apps/kira-space/frontend/src/studio/bridge/apiControl.ts:55 (109 words): wire contract, scope fields.
- packages/git-core/src/model/diff.ts:80 (104 words): state table, row to line mapping.
- scripts/codegraph-duplicates.ts:2 (70 words): grammar, sweep definitions.
- apps/kira-space/internal/graphplane/plane.go:1 (68 words): package doc, wire format of frames.
- packages/theme/src/tokens.css:190 (64 words): file format, palette recipe table.
- scripts/release-on-merge.sh:2 (67 words): usage grammar, subcommands and exit codes.

## Cross-stream

## False positives

- scripts/check-theme-classes.sh:402 codicon.css
- packages/git-core/src/preflight/types.ts:1 checkout.ts
- scripts/releaseretention/main.go:1 releases.json
