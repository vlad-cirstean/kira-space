# v0.4.3

Chapter v0.4.3 (patch), branch `chapter/v0.4.3`, tag `v0.4.3`. First phase `P935` (highest phase: `P934`, chapter
v0.4.2 close). Starts from `main` at v0.4.2 (`70e1ab2cb`).

Owner requests 2026-12-19:
- v0.4.2 removed the task Updates list with its mark seen. That also removed the "what changed" signal for a task
  branch's host pull request and remote branch. Restore it on the PR icon and the branch tags, as plain current facts:
  no seen state, no mark as read, no list, no dot. Facts to cover: new comments and reviews on the PR, approvals and
  requested changes, PR closed without merge, new commits on the remote branch, branch conflicts. Where the CR watcher
  already writes timeline events, the new facts may also land in the task Activity; the owner does not care about the
  timeline otherwise.
- The tooltips in the task lists (branch, PR and similar) look bad. Fix them.
- The "Task folder changed on disk / Review edits" banner is leftover user review (v0.4.1 removed review of agent writes, P923). Remove it with the Accept and Discard flow behind it; a hand edit in the task folder lands like any other write.
- Kira no longer enforces almost anything and is for visibility. Owner asked for an audit of what state `kira.db` still holds against what disk can say (audit only, owner decides cuts).
- Agent usage (token) widget: third request for readable spacing and delimiters between its figures. Do it properly this time.
- Chapter end: one code review round, no non-UI full run (skipped by the owner), then close.

Streams, review and close follow `docs/WORKING_AGREEMENT.md`. Chapter end: last implementation phase, review round 1 (the non-UI full run is skipped at the owner's request), close phase, PR. Owner rule 2026-12-11 (standing): after a chapter PR opens,
also watch the post-merge workflows. Only a failed release is fixed, in a new chapter with its own PR. Any other failing
workflow goes to `docs/architecture/known-open-items.md` for the next chapter.
Owner 2026-12-12 (standing): keep it simple; every plan weighs the simpler, more flexible solution first. Every
user-visible change ships on desktop and mobile; each plan names its phone surface and spec or says why none.
Owner 2026-12-17 (standing): continue without stopping to ask; report defaults at the end.

| # | Phase | Status |
|---|-------|--------|
| P935: PR and branch icons show what changed | Restore, on the PR glyph (`ade/v2/pr/prGlyph.ts`, `PrGlyph.vue`, tooltip lines) and the branch row tags, the facts v0.4.2 dropped: new comments and reviews (counts and "new since" need a source: plan decides whether to re-add the comment and review counts to the host sync or read them live), review decision (approved, changes requested), PR closed without merge, new commits on the remote branch (`UpstreamBehind`), conflicts. Plain current facts only: no seen state, no mark as read, no Updates list, no dot. Plan decides how "new" is expressed without seen state (for example "N since your last push" or the fact itself). Timeline events (`pr.open`, `pr.merge`, `ci.change`) may gain the same facts where the CR watcher already writes events; no new timeline surface. Desktop and phone. Backend flow test and UI spec per `CLAUDE.md` Tests. | Done |
| P936: Task list tooltips | The tooltips on the task lists (Plan cards, Later rows, branch rows, PR glyph, status chips and similar) look bad. Plan audits each hover tooltip on those surfaces, finds why they look bad (layout, spacing, typography, line wrapping, raw text, missing shared tooltip component, inconsistent structure) and fixes them on the shared tooltip primitives, not per surface. Phone has no hover; names its equivalent or says none. Desktop visual specs and goldens updated where shown. | Done |
| P937: Remove the task folder disk banner | Remove the Activity tab banner "Task folder changed on disk" (`AdeDetailsDiskBanner.vue`, `useDetailsDisk.ts`, `DetailsDiskChanges`, Accept, Accept all, Discard, Discard all, the Changes on disk dialog, `diskState` strings, bridge calls and wire types). A hand edit in the task folder lands at once through the same sync as an agent write (role `user`), so nothing stays pending. Plan checks what the held copy (`accepted_sha256`, blob store, `Restore`) still serves: Kira-owned files (`README.md`, `task.yaml`, `state.yaml`) are still restored from it, so only the user-review part goes. Desktop and phone; backend flow test and UI spec per `CLAUDE.md` Tests, adjusted or deleted with the feature. | Done |
| P938: Audit kira.db state | Audit only, no cuts. Classify every `kira.db` table and column: must stay (nothing on disk says it: plan day and order, task status, estimates, colours, branch and worktree registration, session records, event timeline), derivable from disk, or enforcement leftover (for example `task_files` accepted hash, accepted-by, accepted-at and the `review` column, the accepted-bytes blob store, intent rows, proof revision and provenance-diff machinery, anything the P923 and P937 cuts left without a reader). Each classification cites its reader count from `codegraph_explore`, the owning code and the requirement that keeps it. Output is a committed findings doc `docs/architecture/kira-db-state-audit.md` (index line in `docs/ARCHITECTURE.md`) with a proposed cut list the owner can turn into a later chapter. | Done |
| P939: Usage widget readable | The agent usage status bar widget (`AgentUsageItem.vue`, `5h N% · 7d N%`) is hard to read; two earlier passes (P928 colour and gap) did not satisfy the owner. Plan renders the widget (Playwright screenshot, light and dark, as the owner sees it in the status bar and tooltip) before designing, names what makes it hard to read, and fixes it properly: clear delimiters between the windows, label and value separated and aligned, consistent spacing, tabular figures, a divider or gap between the figures and the other status bar items, a tooltip that lists each window on its own row with value, reset time and bar. Desktop visual spec and golden updated; phone if the widget shows there. The implementer looks at the rendered result before finishing and compares against the plan's before screenshot. | Done |
| P940: Close the chapter | Per root `CLAUDE.md` "Closing a chapter": mark this row Done and write its Result (review round 1, non-UI full run skipped at the owner request), append the `<!-- chapter v0.4.3 -->` history block, `git rm -r docs/v0.4.3/`, push, open the PR. Done by one Sonnet implementer, no plan. | Done |

## Results

### P935 (Done)

The host sync reads comment and review totals again (`comments{totalCount} reviews{totalCount}` in `syncPRFields`),
stored in nullable `comment_count` and `review_count` (migration 0148) and carried on `githost.ChangeRequest` and
`adewire.ChangeRequest`; Azure, REST reads and not yet re-synced rows stay nil and show no line. The PR glyph shows
"N comments" and "N reviews" lines in every state (`data-comments`, `data-reviews` on the root), and a closed PR reads
"Closed without merge". `upstreamBehind` becomes the amber `remoteAhead` branch tag (after `notPushed`), a Remote
commits row in the branch tooltip (`ade-branch-tip-remote`) and the phone fact `phone-branch-remote`; the inventory
reports the upstream as a full ref, so `upstreamName` strips `refs/remotes/`. `CRSnap` v2 carries the review decision,
`crsnap.Transitions` adds `closed`, `changesRequested` and `approved`, and the watcher writes them as one new event kind
`pr.change` (Status names the fact; reopen records nothing), rendered by the existing Activity lines on desktop and
phone. Backend halves: `TestChangeRequestGlyphStatus`, `TestKiraTimeline`, `TestPassiveGitRemoteCommits` (contracts
`ade-pr-glyph`, `ade-kira-timeline`, `ade-passive-git`) and `crsnap.TestTransitions`; frontend halves in
`ade-v2-pr-glyph`, `ade-v2-passive-git`, `ade-v2-timeline` and the phone `plan-prs`, `passive-git`, `timeline` specs. The
visual spec `ade-plan-branches` stays unchanged. `wails3` is absent in this sandbox, so bindings were not regenerated
(gitignored; the wire types are hand-written).

### P936 (Done)

Audit: 16 tooltips rendered and screenshotted (`plans/p936-before/`); they looked bad because the PR tip, status tip and
branch tip were three different layouts (bare sentence stack, `TooltipDetails`, hand-built `surface`), the PR tip had no
labels, the branch tip was prose in a fixed 320px box with the Base sentence overflowing its chip, the status tip repeated
each wait, and long ids wrapped badly. Fix on the shared primitive: `TooltipDetails` gains `subtitle`, `testid`, row
`key`, `note`, `noteParts`, `testid`, `noteTestid`, `part`, the `title-aside` and `row-<key>` slots, a `Separator` under
the head, fit-content width up to 384px and 8px padding (`TooltipContent` default variant); the `surface` variant is gone.
The PR glyph tip (`button` and `tooltip` variants) is State, Into and one labelled row per part (`rowLabel`, `rowValue` in
`prGlyph.ts`, keys `space.ade.pr.row.*`; error and warn values toned); `PrStatusLines` serves `inline` only. The branch tip
is one `TooltipDetails`: name and repo tag as title, Status chip with its note, Owner, Base, Commits, Remote commits,
Changes, Worktree, Merged into, Deployed to. Status tip rows show the branch alone (`NeedsItem.subject`, set for rebase
pending, push pending, CI failed, CI running, PR awaiting merge, setup failed, finished) and are keyed by wait id. Guard
`tooltip-body` (1 remaining match, `AdeReviewHeader`) with its `primitives.md` row. Defaults changed from the plan: an
up-to-date deployment keeps its sentence (it names the sha the contract spec asserts), only an up-to-date merge drops it;
the waiting tag's note is dropped when a Base row exists (it said the same); `uncommitted` and `stale merge` rows keep their
`what` (file count and target would be lost); row spacing is `py-0.5` per cell because `KeyValueList` takes no gap class.
Goldens updated and judged by eye: `plan-branch-tip`, `plan-branch-plain-tip` (`ade-plan-branches`), `ade-branch-tip`
(`colour-band`). Phone unchanged (no hover; `inline` PR lines, branch facts and chips already show the same facts).

### P937 (Done)

The Activity tab disk banner and every user review of task folder files are gone: `AdeDetailsDiskBanner.vue`,
`useDetailsDisk.ts`, `diskPrefix`, bridge `DetailsDiskChanges`, `DetailsAcceptDisk`, `DetailsDiscardDisk`, wire
`DiskChange`, `DiskChangesArgs`, `DiskResolveArgs` (`DetailsFolder` takes `TaskArgs`), the `space.ade.details.disk*`
strings, `TaskBoard.DiskChanges`, `AcceptDisk`, `DiscardDisk` with their cache, `taskfiles.Service.Changed`,
`Service.handles`, `Sum`, and the idle watcher (`ade/idlewatch.go`), which only pushed the board for the banner;
`taskWatch.outside` goes too. Owner design replaced the planned hand-edit sync: only the user's own notes are
editable. `UpdateHandover` refuses every row whose source is not `user` (`ErrHandoverReadOnly`, message "Only your own
notes can be edited"), the chain offers Edit on user rows only (`canEditEntry`), and the notes editor's `hardBreaks`
prop is gone. `recordPanelEdit` records nothing until the task has a session row (`AdeSessionsRepo.HasTask`), so the
forward bar appears only after an agent session existed; `panelforward.go` and the bar are otherwise untouched. A save in
the task folder outside an agent's tool window stays on disk unapplied; Kira-owned files are still restored by the held
copy. Tests: flow `TestDetailsFiles` (agent note refused, own note edited), `TestPanelForward` (nothing offered before a
session), `TestDetailsWatch`, `TestProofStaleUserPaths`; UI specs files, notes, rules, autoupdate, watch and
artifacts-open; contracts regenerated and stale keys deleted. `lint:dup` baseline lowered. Deviations from the plan: no
`DetailsSync`, user pass, Refresh button or `useDetailsSync.ts` (plan revised in `plans/P937.md`); `TestDetailsWatch`
waits 900 ms after the run before the late save, since the watcher stops aside from the session state.


### P938 (Done)

Audit only; no code or schema change. `docs/architecture/kira-db-state-audit.md` classifies all 65 tables (stay 44,
projection 10, cache 10, leftover 1) with `R n / W m` reader counts, owner and requirement, plus the blob store and
task folder mirror, and proposes cuts C1-C12 with migration shape, blast radius, dependencies and owner decisions.
Findings: `task_files.accepted_by`, `accepted_at`, `sha256`, `problem` have no reader (C1); `review` and
`TaskFilesRepo.Pending` serve only the dropped gate and `pending` has no writer (C2); proof pending, draft and
`diff`/`origin_ordinal` machinery never outlives one transaction (C3); proof restore, blob store and
`task_file_intents` need owner decisions (C4-C6); dead columns on handovers, branch CR snapshot, proof task links,
metadata cache, file handler previous and `ade_sessions.mode` (C7-C12). `accepted_sha256` stays: the mirror and submit
read it as the last synced hash. Index line added to `docs/ARCHITECTURE.md`; `check-docs` clean. Counts come from a
function-level script plus grep and four `codegraph_explore` calls; a column count reads the Go field, so a shared name
needed manual qualification.

### P939 (Done)

Before shots (`plans/p939-before/`, 8 states x item, left group, whole bar, tooltip, 2x and 1x) confirmed the plan's five
causes: one grey for label and value, four digits in a row with a faint `·`, 4px between Environment and usage, one `–`
for loading, waiting and error, one dense sentence per tooltip row. After: each window is a group (`5h` muted label,
`23%` value in `text-fg`, toned `warn`/`error` from 80/95), a visible `ToolbarSeparator visible` rule between windows and
before the item, 8px each side. Tooltip rows: `{n}% used`, a `Progress` bar (toned at 80/95), `Resets in {left} ({when})`
on its own line. Loading, waiting and error tooltips each carry their own hint. Item stays 18px; bar row unchanged.
Iterations (shots read after each): R1 values `text-fg`, `font-medium`, divider `bg-border` (`#323237`): values clear,
dividers invisible against the bar, fail; R2 divider `bg-subtle/50`: both dividers read, all checklist items pass at 1x
and 2x. Keys: added `used.status`, `resets.status`, `reading.loading`; removed `line.status`. Goldens recorded locally
(WebKit): `agent-usage`, new `agent-usage-left`, `agent-usage-tip` (near-limit). Specs run: `agent-usage` (14),
`ui-leftovers`, `agent-provider`, `status-agents`, `ade-v2-timeline` (49 total in the second four), visual `agent-usage`.
`typecheck`, `lint`, `lint:dead`, `lint:dup`, `lint:cycles` clean, no baseline raised. Phone: none, widget is
desktop-only. One theme, dark. Deviations from the plan: (1) owner override of Default 1, untoned values use `text-fg`
instead of the widget grey, since the before shots showed grey values hard to read; (2) the divider is
`ToolbarSeparator` extended with a `visible` prop, not a bare `Separator`, because guard U104 forbids a vertical
`Separator` outside it (plan declined it); (3) value weight `font-medium` (500), not 600, because guard U11 forbids
`font-semibold`; contrast carries the distinction, spec asserts value heavier than label and colour different.

### P940 (Done)

Close by hand. P935 to P939 delivered. One review round: 7 low findings, all fixed. Non-UI full run skipped at the
owner's request. History block appended, `docs/v0.4.3/` removed.
