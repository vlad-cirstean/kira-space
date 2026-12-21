# v0.4.5

Chapter v0.4.5 (patch), branch `chapter/v0.4.5`, tag `v0.4.5`. First phase `P948` (highest phase: `P947`, chapter
v0.4.4 close). Starts from `main` at v0.4.4 (`76ec1a377`). The prepared contracts and reduction chapter follows as
`docs/v0.4.6/SPEC.md` on `chapter/v0.4.6`.

Owner requests 2026-12-21:
- The "last said" line of an agent (`AdeLastSaid`, shown on the Sessions row, the task card, the task panel agents list
  and the phone task row and screen) shows the suggested reply, or the recap, instead of the last thing the agent said,
  and it can show what a subagent said. It must show only what the task's own agent said last, never a subagent's and
  never a suggested reply or recap. Also the text varies in length, so the row changes height: show it at two lines all
  the time.
- The agent usage status bar widget (`AgentUsageItem.vue`, `useAgentUsage`) uses different colours per part. Owner has
  asked five times: one colour for all of it, only spacing between the label and its value and between the two values.
- Chapter end: one code review round, then close. The prepared chapter v0.4.6 follows.

Streams, review and close follow `docs/WORKING_AGREEMENT.md`. Chapter end: last implementation phase, review round 1,
close phase, PR. Owner rule 2026-12-11 (standing): after a chapter PR opens, also watch the post-merge workflows. Only a
failed release is fixed, in a new chapter with its own PR. Any other failing workflow goes to
`docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.
Owner 2026-12-17 (standing): continue without stopping to ask; report defaults at the end.
Owner 2026-12-21: run 3 phases in parallel where possible; finish all planned work without asking.

Batch: P948, P949 and P950 run as three parallel streams (P948 data source, P949 layout of the same component, P950 an
unrelated widget); `AdeLastSaid.vue` is the one small shared file (P948 passes the right text, P949 sets the layout).

| # | Phase | Status |
|---|-------|--------|
| P948: Last said is the agent's own last message | Find where the last-said text comes from (the agent session's last assistant text, `AdeLastSaid.vue`, its callers `AdeSessionsRow`, `AdeTaskCard`, `AdeMainAgents`, `PhoneTaskRow`, `TaskScreen`, and the backend field behind it) and make it the last message the task's own agent wrote: never a suggested reply, a recap or summary entry of the transcript, and never text from a subagent or sidechain. Plan names the transcript events and how a subagent and a recap are told apart, and how a session with no own message yet reads. Desktop and phone; flow test and UI spec per `CLAUDE.md` Tests. | Open |
| P949: Last said fixed at two lines | `AdeLastSaid` takes exactly two lines of height in every place it shows (desktop Sessions row, task card, panel agents list, phone row and screen): clamp longer text at two lines with an ellipsis, reserve two lines for shorter text so the row never changes size. Tailwind utilities (`line-clamp-2`, a min height from the line height), no scoped style. UI specs assert the height is the same for short, long and empty text; phone spec likewise. Same component as P948: this phase owns the layout, P948 owns the text. | Open |
| P950: Agent usage widget one colour | `AgentUsageItem.vue` (status bar, `useAgentUsage`): one text colour for the whole widget (the status bar item's own foreground, no per-part tone, no warn or danger colouring), a fixed gap between a label and its value and a larger one between the two parts. Plan names today's colours and where they come from, and the phone surface or says there is none. UI spec asserts all parts share one computed colour and the gaps. | Open |
| P951: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result, append the `<!-- chapter v0.4.5 -->` history block, `git rm -r docs/v0.4.5/`, push, open the PR. Done by one Sonnet implementer, no plan. | Open |

## Results
