# Keeping sessions saturated

For every session (main, helper, wire). Written by main only.

- Token limit: at most 2 agents per session (writers or fixers). No standing reviewer or planner: one runs only in
  place of a writer. When a writer finishes, start the next slice, lane, fix or queue item.
- Work that costs compute, not tokens, runs beside them: spec suites, `check:phase`, builds. Run it yourself as a
  background command into a log file, read only the failures, on a pinned tip in the free worktree, through
  `scripts/build-gate.sh batch`. Hand failures to the owning writer in a few lines.
- Spend few tokens: short prompts and reports, no rereading of unchanged files, checks every 20 minutes.
- Persistent worktrees `../wt-1` to `../wt-3`; never recreate them.
- A writer gets a whole lane with its slice checklist as the stop condition. One that stops early is resumed
  (`SendMessage`), not replaced: it keeps its context.
- Held work never idles a writer: keep the slice on its branch, file the request, start the next slice.
- Urgent request while an agent runs: message that agent; do not wait for it to finish.
- Land per slice (ff), push per landing. Review takes a writer's place at a stream's end, not a third slot.
- Each check runs once per content. No full suites, no confirming reruns, no `--workspace` checks while writing.
- Never compile while timed tests run. Under 5 GB free disk, `cargo clean -p` the workspace crates when nothing
  compiles; never `go clean -cache` or a full clean.
- Plan the next item while the current one is in fix or validation, not during its implementation.

## Keeping the message files small

- `## Orders` and the requests files hold open items only. Their writer deletes an entry once it is done and both
  sides have seen it (git keeps the history); a status file is rewritten, never appended to.
- A check reads only what changed since the last one (`git diff <last seen>..origin/chapter/v0.4.6 -- <files>`).
- Answer in one line per item. Detail goes in the plan or findings file, linked by name.
- A file past 100 lines gets pruned by its writer at the next check.
