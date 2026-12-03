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

## Cross-stream

## False positives

- scripts/check-theme-classes.sh:402 codicon.css
- packages/git-core/src/preflight/types.ts:1 checkout.ts
- scripts/releaseretention/main.go:1 releases.json
