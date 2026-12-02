# v0.3.29

Chapter v0.3.29, branch `chapter/v0.3.29`, tag `v0.3.29`. First phase `P801` (highest phase: `P800`,
chapter v0.3.28 close). Housekeeping chapter; starts from `chapter/v0.3.28` and rebases onto `main`
before its PR opens, after the v0.3.28 PR merges.

Owner request 2026-12-02. Phases run in table order unless the owner batches them. P803 supersedes the dropped v0.3.28 P799 (changelog-style comment bloat): it also strips that. Its prior
plan is kept as input: `plans/P803-prior-v0.3.28-P799.md`. Renumbering: v0.3.28 now ends at `P799`, so
this chapter's phases shift down by one (P801 becomes P800, etc.) once the running implementers land.

| # | Phase | Status |
|---|-------|--------|
| P801 | Tailwind sweep: find every place that styles with hand-written CSS (`<style>` blocks, `.css` files, inline `style` attributes, CSS-in-TS) where Tailwind utility classes can do the job, and convert it; AI habit is plain CSS. Keep CSS only for what Tailwind cannot express (keyframes the config lacks, third-party overrides such as Monaco, SlickGrid, Mermaid, selectors on generated markup), each remaining block with a one-line reason; visuals unchanged (visual suite is the guard, baselines recorded by PR CI) | Not started |
| P802 Part 1 | Dependency upgrade (all but SlickGrid 6): every Go module and npm package to its latest release, runtimes excluded (Go toolchain, Bun, Node, Chromium, Playwright browsers), Wails v3 included (now a stable release, no longer beta: move from the pre-release pin to the stable tag, drop alpha/beta-only workarounds and docs wording); one library at a time within a group, tests between groups; breaking changes fixed in the same phase; licence of each changed package re-checked (fully open source only); bindings regenerated | Not started |
| P802 Part 2 | SlickGrid 6 upgrade: v6 removes frozen panes, so the `kiraSlickGrid.ts` subclass, grid CSS, scroll rendering and row-clone test helpers need a rewrite; own Opus plan `plans/P802-part2.md` after discovery against v6 source; visual and timing risk | Not started |
| P803 | Comment concision sweep: over the longest comments and the files with the most comment lines (even when each comment is fine alone), goal is much shorter comments: keep only the essential, useful part (non-obvious why, constraint, workaround) in concise terse language (repo style: no filler, fragments fine); success is far fewer comment lines: measure total comment lines and tokens before and after, plan sets a numeric line-cut target, Result reports it; delete what restates code or is stale, rewrite a real why to one or two lines; drop all historical narrative that is not needed to understand the code today (what it used to do, why it changed, phase/chapter/P-number references, "now"/"no longer"/"previously"/"was" wording, removed-feature mentions); comments only, no code change (proof as in v0.3.28 P799) | Not started |
| P804 | Unify MCP tools on jq: the SQL tools (`run_query`, kept scripts, approvals; `dbmcp/jsscript.go`, `query_script.go`, `kept_script.go`, `internal/jsengine`) are the last tools still taking JS scripts; every other tool already uses jq. Move them to the same jq model so all tools behave alike (same input shape, same result shaping, same approval and card display); then remove what JS scripts leave unused (goja engine, script cards, `js-beautify` and `approvals/formatScript.ts` if nothing else needs them). Opus plan decides the exact scope after discovery | Not started |
| P805 | Chapter close | Not started |

## P801

Plan: `plans/P801.md` (Opus).

Owner request 2026-12-02: check that Tailwind is used everywhere it can be instead of CSS. Plan measures first (count of `<style>` blocks, CSS files, inline styles per area; frontend, packages), classifies each (convertible, needs a Tailwind plugin or token, genuinely CSS), and splits into streams by directory.

### Result

## P802 Part 1

Plan: `plans/P802.md` (Opus). SlickGrid 6 is held for Part 2.

Owner request 2026-12-02: update dependencies to the latest versions, skip runtimes, upgrade Wails. Plan checks the Wails v3 stable release notes for API and CLI changes first, then lists every manifest (`go.mod` files, root and workspace `package.json`, nested test modules, CI action pins, Docker image tags used by tests only if they are dependencies not runtimes), current against latest, breaking changes, upgrade order and the checks between groups.

### Result

## P802 Part 2

Plan: `plans/P802-part2.md` (Opus), written when Part 1 lands.

### Result

## P803

Plan: `plans/P803.md` (Opus).

Owner request 2026-12-02: sweep comments for concision, clarity and relevance, at least the longer ones and the files with many comments. Also removes changelog-style comment bloat (comments narrating phase history, fixes or moves; replaces dropped v0.3.28 P799, see its prior plan). Plan re-measures on the tree and sets a cut target for the longest comments (multi-line blocks to one or two lines) and comment-dense files.

### Result

## P804

Plan: `plans/P804.md` (Opus).

Owner request 2026-12-02: all tools should use jq like the others; the SQL tools are the only ones still on JS scripts. Point is one uniform tool behaviour; removing `js-beautify` is a likely consequence, not the goal. Plan inventories every MCP tool by input/result model, lists behaviour the JS scripts offer that jq cannot (and the replacement), migration of kept scripts and saved approvals (patch bump: migration allowed only from the previous minor's last patch), tests on both halves of the IPC boundary, and the docs/prompt text changes (exec tool grammar, budgets).

### Result
