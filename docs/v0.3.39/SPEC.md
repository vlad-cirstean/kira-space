# v0.3.39

Chapter v0.3.39, branch `chapter/v0.3.39`, tag `v0.3.39`. First phase `P900` (highest phase: `P899`, chapter
v0.3.38 close). Starts from `main` at v0.3.38 (`78aa9e3ab`).

Owner request 2026-12-17: fix what v0.3.38 broke and the rules Kira keeps breaking. Phases run in table order
as parallel streams (cap 3) per `docs/WORKING_AGREEMENT.md` "Streams": stream A P900, stream B P901, stream C
P902 then P903 (both rework the task card and header, so one stream, in order). Chapter end: last phase, one
non-UI full run in parallel with 1 review round, close phase, PR. Owner 2026-12-17: close the chapter itself when
its phases are done, no approval step.

Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a failed
release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.

| # | Phase | Status |
|---|-------|--------|
| P900: Agent usage widget | Owner 2026-12-17: after the last chapter the agent usage widget no longer sees the 5h limits. Root-cause the regression (find the commit that broke it with git history and the widget's data path: usage source, parser, store, display) and fix it. The widget's label and value look the same and are hard to read: give label and value distinct, readable styling in both themes. Tests: flow or unit test on the usage data path where it is complex, UI spec for the widget on desktop and phone if the phone shows it; real `claude` row only if the usage source is a `claude` call. | Pending |
| P901: Kira never blocks | Owner 2026-12-17: Kira only tracks what happens and never blocks anything. The agent may use any tool or command the owner has not explicitly denied. Kira had added a `claude` deny rule without a reason; the owner asked to drop it, and it came back. Find every Kira-added deny, disallow, permission-block or approval-gate rule on the agent's tools and commands (launch flags, settings written for the agent, hook answers, stop gates that block, MCP tool allowlists), find which commit re-added the removed one and why, remove every Kira-originated block (owner-set deny rules stay), and add a guard (lint rule or test in the repo's guard family list plus a note in the architecture doc) so Kira cannot add a block again without failing the build. Plan weighs what the stop gates and approval flows already do against this rule and names which stay (they track and remind, never refuse). Tests: flow test, guard test; real `claude` row on Sonnet if launch settings change. | Pending |
| P902: Start and archive buttons back in place | Owner 2026-12-17: the Start and archive buttons must be where they were before, in the task (card) and the task detail (panel header). Find the pre-v0.3.38 placement with git history and restore it, keeping the P897 behaviour (Start works with no branch, shows while the orchestrator is off) and the phone parity. Tests: UI spec and phone spec on a shared contract; visual baselines from the CI artifact. | Done. Result: owner pick Option 2 (v0.2.29 detail toolbar, decided by the orchestrator as default). Card has no Start. Panel action bar leads with Start (shown while the orchestrator is off, no branch needed), then labelled Archive (`ade-panel-archive`, pending check shared through `useTaskMenu.archivePending`), then Review, Files, more. Menu Archive stays. Phone Start moved into the task head; the phone has no archive (never had). `HEAD_AIM` removed from 24 specs. Specs: task-start, archive button, kira-requests, mobile task-start (all changed ui specs and mobile pass). Visual baselines stale, re-record from CI. |
| P903: Agent status indicator | Owner 2026-12-17: the task agent statuses are wrong. An empty grey circle means no agent is open. The checkmark means at least one agent is open but none is running. Review the full state set (needs input, running, unseen, idle, finished, none) against this meaning on the task card, shelf row, header and phone, correct the mapping and tooltips, and keep input, running and unseen as they are. Runs after P902 (same card and header files). Tests: UI spec and phone spec on a shared contract. | Pending |
| P904: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.3.39 -->` history block, `git rm -r docs/v0.3.39/`, push, open the PR. Done by one Sonnet implementer, no plan. | Pending |
