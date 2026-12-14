# v0.3.38

Chapter v0.3.38, branch `chapter/v0.3.38`, tag `v0.3.38`. First phase `P897` (highest phase: `P896`, chapter
v0.3.37 close). Starts from `main` at v0.3.37 (`cd8fed311`).

Owner request 2026-12-14: the orchestrator model does not work for starting a task. A task needs no manual branch
pick: the orchestrator starts without one, and a starting repo may be set so the agent starts there. The Start button is
always on the task; the user never goes through the Sessions menu plus button. The orchestrator is how the user
interacts with a task. Chapter end: last phase, one non-UI full run in parallel with 1 review round, close phase, PR.
Owner 2026-12-14: close the chapter itself when the phase is done, no approval step.

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a failed
release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.

| # | Phase | Status |
|---|-------|--------|
| P897: Start without a branch | Owner 2026-12-14: a task with an orchestrator starts with no branch and no worktree selected. Optional starting repo: when set, the orchestrator starts in that repo's directory; otherwise it starts in a neutral directory. Nothing else is required of the user. The Start button sits on the task itself (task panel header, task card, phone `TaskScreen`), always shown while the orchestrator is down, never disabled for want of a worktree and never only inside the Sessions tab plus menu; the Sessions menu stays for extra terminals and agents. Plan inventories the gates in `launchTargets` (`board/taskLaunch.ts`: `noWorktree`, `branch.name !== ''` filter), `useTaskLaunch.startFirst`, `AdeOrchestratorState`, the backend start path and where the orchestrator's working directory comes from today. Tests: flow test and UI spec on a shared contract, phone spec; real `claude` row if the start path changes how the agent is launched. | Pending |
| P898: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.3.38 -->` history block, `git rm -r docs/v0.3.38/`, push, open the PR. Done by one Sonnet implementer, no plan. | Pending |
