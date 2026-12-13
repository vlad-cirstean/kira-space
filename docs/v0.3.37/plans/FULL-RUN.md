# v0.3.37 non-UI full run (base 70b3d675e)

dockerd started by hand. Go built with CGO_ENABLED=1; deadcode and govulncheck run without it (they load darwin packages).

## Results
- go build ./..., go vet ./...: pass.
- typecheck (all 10 projects): pass.
- lint (biome + lint:rules incl. checkprompts, check-docs), lint:dead, lint:skips, lint:cycles, lint:deps, lint:licenses, lint:dead:go, lint:go (golangci-lint): pass after fixes below.
- lint:dup: pass, baseline lowered with --update.
- audit:go, audit:js: pass, no findings above baseline.
- go test -race ./...: 158 packages ok, 4 failed (fixed below); adeflow alone exceeds 25m under -race, run as CI shards.
- adeflow shards rest/adeflow1 (105 tests, 684s) and rest/adeflow2 (105 tests, 583s) with -race: pass.
- agentmcp, llmpromptsflow, termflow -race rerun: pass.
- test:unit (covers site scripts and packages): 1994 pass, 0 fail, 192 files.
- verify:packaging: all checks passed (shellcheck and app bundle checks skipped: tools absent).
- test:flows (go test -p 1 -timeout 25m): 30 packages ok.

## Failures and root causes
- gofmt in ade/timeline.go (lint:go): unformatted struct from feat(ade) stop-sync commit. gofmt -w.
- dup baseline had slack: lowered with lint:dup --update.
- agentmcp TestToolSchemaBudget: orchestrator tools/list 1014 > 1013 after step.decide action text grew. Trimmed text, budget unchanged.
- llmpromptsflow TestList: expected 139 prompts, registry has 141 (three entries added, count updated once). Count set to 141.
- termflow TestSmartScriptResume: contract smart-resume.json stale after resume line shortened. Regenerated with KIRA_CONTRACT=write, diff is the removed "(files, git, running processes)".
- adeflow package timeout (25m, -race): 210 tests at ~4s harness setup; not a hang. CI shards it.

## Not run
Playwright ui/visual/ui-timing/screenshots, real claude rows, complete container suite, e2e-real, compat, matrix.
