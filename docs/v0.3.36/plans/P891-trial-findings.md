# P891 trial findings

Two measuring runs (2026-12-13, CLI 2.1.330, Sonnet, no cap). Both ended on the 15 min wall stop: the
task finished in about 90 s, but the quiescence check counted the CLI's idle `Notification` as a last
event (test bug, fixed in the next commit). Run 1: 862,553 orchestrator tokens, 0.2415 USD. Run 2:
799,344 tokens, 0.2288 USD. The spawned agent's session was lost (a stopped session drops its terminal
id; fixed), so spawned-agent spend and its calls are not in these numbers. A rerun with the fixes
was not made (paid-run limit of the plan); the token cap default stays 0 until one is.

Open items for the owner (no fix here, no `SPEC.md` row):

| Id | Gap | Evidence | Severity |
|---|---|---|---|
| F1 | A playbook phase name ("Build") is not a valid agent name (lowercase only): the first `agent.spawn` is refused, the orchestrator retries lowercase. The refusal names the rule but its `fix` shows an unrelated example (`reviewer` on `api`). | run 2 `calls.jsonl` call at 49:24: `1 invalid ... name is lowercase letters, digits and dashes ...`; accepted retry at 49:27 (`build`). Same in run 1. | Low |
| F2 | No `state` action writes a task link; the orchestrator hand-edits `links.yaml` (G1 confirmed). It invented a placeholder URL in run 2 and linked the task README in run 1. | both runs: one `Edit` on `<task folder>/links.yaml`, no refusal; final step note "placeholder URL". | Low |
| F3 | A fresh orchestrator is not told where playbooks live (G2 confirmed): it finds the folder only because the trial prompt gives the path. Its first calls are `ls` of the task folder and `cat` of the folder's generated README. | run 2 calls 49:11, 49:12 (Bash). | Medium, depends on whether the real brief names the folder |
| F4 | Finished step shows its playbook substeps unticked ("[x] 1 Plan  (0/1)", "Substeps: 2/4") when the orchestrator finishes a step without `steps.set`-ticking its substeps. Shown as is on the rail. | run 1 final `StepsText`. | Low, display question |
| F5 | Orchestrator `status.set` repeated with the same value (`building` twice, run 1 and 2), and `repo.declare` called after `step.decide` in run 2: model behaviour, no Kira refusal. | calls 49:25 and 49:28. | Info |

Hypotheses not confirmed:

- G3 (stop gate answers leave no trace): no `Stop hook feedback` line in the orchestrator transcript;
  the agent transcript was not read. Unknown.
- G4 refuted: the exec call has an op row (`exec/git`, 1 row), under category exec, not mcp.
- G5 partly closed: the transcript carries `cost-state` (`totalCostUSD`), so the report has USD per
  session; Kira itself still records none.
- G6, G7: not exercised (one worktree per repo; one refusal, not a misread).

No Kira fault: no `MCP error` result, no op row in error, `Board` answered, every accepted call has its
timeline event, `StepsText` matches `state.yaml`, the exec push (one approval answered) reached the
bare remote. Permission dialogs pressed: 2 per run (the allow list missed a tool shape; the dialog
text is not in the report yet).
