# Keeping sessions saturated

For every session (main, helper, wire). Written by main only.

- 3 writer streams busy at all times, plus a reviewer (or planner) in the fourth slot. A writer finishes, stops or
  is held: fill the slot at once with the next slice, lane, fix or queue item. Check this at every agent
  notification and every 10-minute check.
- Persistent worktrees `../wt-1` to `../wt-3`; never recreate them.
- A writer gets a whole lane with its slice checklist as the stop condition. One that stops early is resumed
  (`SendMessage`), not replaced: it keeps its context.
- Held work never idles a writer: keep the slice on its branch, file the request, start the next slice.
- Urgent request while an agent runs: message that agent; do not wait for it to finish.
- Land per slice (ff), push per landing. Review runs beside writing on landed slices, not as a gate before the next.
- Each check runs once per content. No full suites, no confirming reruns, no `--workspace` checks while writing.
- Never compile while timed tests run. Under 5 GB free disk, `cargo clean -p` the workspace crates when nothing
  compiles; never `go clean -cache` or a full clean.
- Plan the next item while the current one is in fix or validation, not during its implementation.
