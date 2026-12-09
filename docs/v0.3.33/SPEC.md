# v0.3.33

Chapter v0.3.33, branch `chapter/v0.3.33`, tag `v0.3.33`. First phase `P850` (highest phase: `P849`,
chapter v0.3.32 close). Starts from `main` at v0.3.32 (`061c41790`).

Owner request 2026-12-09 (second): after P850, an in-depth code review of the ADE module, chunked by e2e
functionality (each slice traced frontend to bridge to backend to git, runner and MCP), never by file. Three
parallel streams, one Opus reviewer per slice covering architecture/security, correctness and business
logic, and performance. Reviewers report only; findings go to `plans/` and are committed before any fixer
starts. Fix phases (rows added after the findings land) run per stream the same way.

Owner request 2026-12-09: run the real `claude` tests after v0.3.32 and open a PR for what they find.
Run on v0.3.32 and v0.3.31: `TestAdeReviewLost` fails on both, so it predates the chapter. `TestAdeManualSession`,
`TestAdeRestoreSessionContinue` and `TestAdeReviewStep` failed once at 90 to 180 s and passed on rerun
(model latency, not a regression).

| # | Phase | Status |
|---|-------|--------|
| P850: `TestAdeReviewLost` fails on real claude | Root-cause and fix: `review_test.go:195` "condition not met within 3m0s" on v0.3.31 and v0.3.32. Fix the product bug, or the test if the test is wrong. Rerun `TestAdeReviewStep|TestAdeReviewLost` with `-count=1` after the fix. | Todo |
| P851: ADE review, stream A: task lifecycle and board | Slice: create task/branch/worktree/folder, taskwf/workflows/steps/runengine/runs, board state/refresh/remote/step/writes, status, archive, details (edit, submit, migrate, drafts), plan, queue cycle, orchestrator, setup, task files and watch. Frontend: `ade/v2/{board,plan,details,state,status,notes,later,needs,request,settings,shell,panel}` and `ade/state.ts`. Findings in `plans/P851-findings.md`. | Todo |
| P852: ADE review, stream B: agent execution | Slice: launches, sessions and stage sessions, tracker and holders, hooks, runner runs and grants, host tasks and host link, sandbox, agents and agent tools, ADE MCP tools (details, db, proof), smart steps and automation, restore, recover and resume, live work and Stop all, idle watch. Frontend: `ade/v2/{sessions,run,agents,automation,stage,services,context,port}`. Findings in `plans/P852-findings.md`. | Todo |
| P853: ADE review, stream C: review and delivery | Slice: review, review step, comments, send, sync, working copy, rebase (check, prompt, verify), git intercept, repo, facts, push, merge and PR, links, Jira and found links, handover, deploy, artifacts and artifact host, files window and disk changes, updates, repo config. Frontend: `ade/v2/{review,pr,files,links,artifacts,repos,updates,jira,pushMerge}`. Findings in `plans/P853-findings.md`. | Todo |
