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

## Cross-stream

## False positives

- scripts/check-theme-classes.sh:402 codicon.css
- packages/git-core/src/preflight/types.ts:1 checkout.ts
- scripts/releaseretention/main.go:1 releases.json
