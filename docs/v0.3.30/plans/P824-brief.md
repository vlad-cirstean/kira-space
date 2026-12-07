# P824 brief: agents use Kira correctly

Owner request. Source for the SPEC row and the Opus plan. Last phase of v0.3.30, after P823.

## Problem

- Agents are confused about how Kira works.
- They edit the task files wrong on first try.
- Kira does not learn about worktrees and branches, because the agent forgets to call the tools.
- Owner must remind agents to add links.
- Kira cannot derive content (links, notes, status). Agent supplies it. Kira can only detect that no update call happened.

## Scope

1. Simplify the agent-facing tools and instructions so they are as easy for AI as possible: fewer tools, fewer
   parameters, one obvious call per job (task files, worktree and branch registration, links), tool descriptions
   state when to call.
2. Fix first-try mistakes editing task files: find the common wrong edits in code and tests, make the right path
   the easy one, make errors say the exact fix.
3. Post-compact reminder: small, static text re-injected after a compaction. Claude via `SessionStart` hook with
   `compact` matcher passed in Kira's own settings. Check whether opencode has an equivalent; if not, say so.
4. Cache rule: no change to the cached prefix per turn. Any dynamic reminder appends at the tail only.

## Out of scope

- Kira-side detection or derivation of content. Survey of `agentmcp` was stopped by the owner as of no value.

## Constraints

- Opus plan first (CodeGraph `codegraph_explore` before Read/Grep), then Sonnet implementer.
- Feature tests split at the IPC boundary: flow test and UI spec where UI is touched.
