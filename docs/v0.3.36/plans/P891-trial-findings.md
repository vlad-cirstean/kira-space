# P891 trial findings

Three runs (2026-12-13, CLI 2.1.330, Sonnet, no cap). Runs 1 and 2 ended on the 15 min wall stop: the
task finished in about 90 s, but the quiescence check counted the CLI's idle `Notification` as a last
event (fixed), and the spawned agent's session was lost on stop (fixed). Run 1: 862,553 orchestrator
tokens, 0.2415 USD. Run 2: 799,344 tokens, 0.2288 USD.

Run 3 (with both fixes) read the spawned agent's transcript: orchestrator 762,099 tokens, 0.2297 USD;
agent `build` 296,278 tokens, 0.1468 USD; total 1,058,377 tokens, 0.3765 USD. Token cap default is 2x
the total: 2,120,000. It still ended on the wall stop: the orchestrator's last non-idle hook event was
`SubagentStop` (trails the `Stop` once the spawned session ends), not `Stop`. The quiescence check now
skips `SubagentStop` too; not rerun (paid-run limit), so the stop reason of the next run is unconfirmed.
The flow itself finished in about 40 s: 30 calls, 29 accepted.

Open items for the owner (no fix here, no `SPEC.md` row):

| Id | Gap | Evidence | Severity |
|---|---|---|---|
| F1 | A playbook phase name ("Build") is not a valid agent name (lowercase only): the first `agent.spawn` is refused, the orchestrator retries lowercase. The refusal names the rule but its `fix` shows an unrelated example (`reviewer` on `api`). | run 2 `calls.jsonl` call at 49:24: `1 invalid ... name is lowercase letters, digits and dashes ...`; accepted retry at 49:27 (`build`). Same in run 1. | Low |
| F2 | No `state` action writes a task link; the orchestrator hand-edits `links.yaml` (G1 confirmed). It invented a placeholder URL in run 2 and linked the task README in run 1. | both runs: one `Edit` on `<task folder>/links.yaml`, no refusal; final step note "placeholder URL". | Low |
| F3 | A fresh orchestrator is not told where playbooks live (G2 confirmed): it finds the folder only because the trial prompt gives the path. Its first calls are `ls` of the task folder and `cat` of the folder's generated README. | run 2 calls 49:11, 49:12 (Bash). | Medium, depends on whether the real brief names the folder |
| F4 | Finished step shows its playbook substeps unticked ("[x] 1 Plan  (0/1)", "Substeps: 2/4") when the orchestrator finishes a step without `steps.set`-ticking its substeps. Shown as is on the rail. | run 1 final `StepsText`. | Low, display question |
| F5 | Orchestrator `status.set` repeated with the same value (`building` twice, run 1 and 2), and `repo.declare` called after `step.decide` in run 2: model behaviour, no Kira refusal. | calls 49:25 and 49:28. | Info |

Hypotheses:

- G3 (stop gate answers leave no trace): not exercised. Run 3 read both transcripts: 0 `Stop hook
  feedback` lines. The agent called `step.finish` itself, so the gate had nothing to answer. Unknown.
- G4 refuted: the exec call has an op row (`exec/git`, 1 row), under category exec, not mcp.
- G5 partly closed: the transcript carries `cost-state` (`totalCostUSD`), so the report has USD per
  session; Kira itself still records none.
- G6 not exercised: the orchestrator gave `worktree` (a path) to `agent.spawn`, one worktree per repo
  existed. Unknown.
- G7 not exercised for a step agent; one refusal (F1) showed the orchestrator reads a refusal fine: it
  retried lowercase at once.
- F6 (new): the agent hand-wrote `handovers/draft-step.md` (its own handover draft, as the prompt asked)
  and its first `Read` of a path in its worktree failed (no such file): model behaviour, no refusal.

No Kira fault: no `MCP error` result, no op row in error, `Board` answered, every accepted call has its
timeline event, `StepsText` matches `state.yaml`, the exec push (one approval answered) reached the
bare remote. Permission dialogs pressed: 2 per run (the allow list missed a tool shape; the dialog
text is not in the report: the run only counts them (run 3: 2) and the temp home is gone. Capturing the
text needs a code change in the dialog approver and a paid rerun.)
