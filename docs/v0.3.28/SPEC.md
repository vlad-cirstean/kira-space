# v0.3.28

Chapter v0.3.28, branch `chapter/v0.3.28`, tag `v0.3.28`. First phase `P769` (highest phase: `P768`,
in `docs/history/07-v0.3.15.md`, chapter v0.3.27).

Code review: round 1 done after P777 (fixed; it covered only the middle of the chapter). Owner decision 2026-12-02: no more review before the end. After the last implementation phase (P795 Part 4, added after P798 landed and run last): one non-UI full run, then the owner saw the exec tool screenshots (P795, P798) and approved. Then 2 new review rounds, each over the entire chapter: the full diff since base `4a9850e9f` (`origin/main`, v0.3.27; 322 commits), earlier rounds' fixes included (round 1: 8 findings, round 2: 9 findings, all fixed), then close (P799).

Batch (owner request): up to 3 phases run as concurrent streams, see `plans/batch.md`. Batch A: P770,
P771, P772. Batch B (after P771 lands): P773, P774, P775. P776 and P777 follow as streams free up.

| # | Phase | Status |
|---|-------|--------|
| P769 | Generic `exec` MCP tool: parsed shell, per-binary renderers, audited approvals, allow/deny rules and a response `select` filter; kubectl and restricted curl first, with side-by-side screenshots against `kube_read` and `api_request` | Done |
| P770 | Task list: border in the task colour, selected card keeps a same-width white border; drop the left ink stripe on tinted rows | Done |
| P771 | CLI registry in Settings (binary, install steps, detection, renderer table) and one rule model shared by every `exec` tool | Done |
| P772 | Git module slimming: remove stacks, undo, cherry-pick, revert, reset, global stash, sequencer buttons, stash-apply prediction | Done |
| P773 | Remove the kubernetes module (cluster browser included) and the `api_request` tool, behind a parity gate against `exec` | Done |
| P774 | `exec` renderers for docker and gh | Done |
| P775 | Git through `exec` with audit, reconcile external branch changes, remove the ADE branch tool | Done |
| P776 | `exec` commands in the ops panel with a working Stop | Done |
| P777 | Remove the lease tool and its queues | Done |
| P778 | Exec approval card readability: docker, kubectl, gh (git, curl raw text) cards show the command tokenised, syntax-highlighted and wrapped one flag per line (flags grouped target/behaviour/output) like the SQL and API cards, plus labelled facts (effect, target, key parameters) and engineer-level notes on consequential flags (`--force`, `--privileged`, `--rm`, `-v`, `--squash`, `--grace-period=0`); raw command collapsed by default behind a disclosure on every exec card with a complete structured view, curl included (`outsideSubset` raw cards stay expanded); owner screenshots before and after | Done |
| P779 | Runs module: plus opens a terminal directly | Done |
| P780 | Drop faker outside the API module: remove faker (fake-data generation: the library/dependency and every feature built on it) from the Studio module and every other place it is used, except the API module (HTTP request client), where it stays for now; the plan inventories every use (frontend and Go, settings, i18n, docs, tests), removes dependencies that become unused, keeps API-module behaviour intact (with its tests), and drops stored data/settings for removed features only where a migration is needed (minor-bump rule: no legacy code) | Done |
| P781 | Remove the HTTP request timing timeline: `httpclient/timeline.go`, `TimelinePane.vue` and their tests; keep total duration (audit A13) | Done |
| P782 | Cookie jar: swap the forked `httpclient/cookiejar` for stdlib `net/http/cookiejar`, drop `Entries`/`Delete` and the cookie inspector pane; keep clear-jar and the disable-cookie-jar setting (audit A9, simplify) | Done |
| P783 | EXPLAIN plans: drop the TypeScript plan parsers (`planParsers/*`, `plan.ts`, `planIssues.ts`, composer in `explain.ts`) and render plans from Go `queryplan` through one bridge call; move fixtures to `queryplan/testdata/` (audit A11, merge into Go) | Done |
| P784 | Remove `scripts/docshistory`, the legacy history renderer, with its docs references and tests (audit D6); chapter close stays hand-written | Done |
| P785 | Remove mutation testing tooling and its docs, scripts, config and CI wiring (audit D17) | Done |
| P786 | CLI discovery: merge the three near-duplicate probe stacks (`gitclient/discovery.go`, `githost/github/discovery.go`, `githost/azure/discovery.go`, plus similar runners) into one generic CLI-probe helper, keeping per-CLI behaviour (Xcode shim gate for git, per-org auth for az) (audit C10, simplify) | Done |
| P787 | ADE archived tasks: drop the bespoke `AdeArchivedPanel` and render archived tasks in the regular panel in readonly mode; shrink the backend archived read (PR snapshot, stored comment listing) accordingly (audit F13, simplify) | Done |
| P788 | Commit search: one engine instead of JS plus Go RE2 dialect translation; drop `gitsearch` dialect/literal translation, the differential runner and their tests; the plan names the engine and checks its license (audit G11, simplify) | Done |
| P789 | Remove the dotenv bulk variables editor: `packages/api-core` `dotenv.ts`, `BulkVariablesEditor`, Go `VariablesRepo.ApplyBulk`, partial `variablesForm.ts` and tests (audit G13) | Done |
| P790 | Remove the Docker image registry link: Go `imageregistry.go`, `registry.go`, UI lines and tests (audit G15) | Done |
| P791 | Two-app seam leftovers in `packages/workbench` and `packages/shared`: collapse factory indirection kept for a second app (optional context fields, `createCoreControl`, `createTerminalsStore`, `createCustomScriptsStore`); keep `createTabsStore` (two instances). The plan measures first and names every collapse (audit G18, simplify) | Done |
| P792 | Exec subset and one-view cards: the command string stays, but the accepted grammar is a strict registry subset (verbs, flags, value shapes) and the card is one structured view with no duplicated info (summary headline and detail rows merge into the typed view); only a one-line agent reason stays; outside-subset keeps its raw card, and the tool text tells the agent to prefer the subset and use raw only when really necessary (owner decision 2026-12-02) | Done |
| P793 | Exec card as typed fields: the approval shows the parsed command as labelled fields (action, resource, namespace, replicas, image, repo, method, URL, body...) like the SQL card, never flags, backslashes or shell syntax; the command text lives only behind the Raw command disclosure; outside-subset cards keep the verbatim command (owner feedback 2026-12-02 on P792 cards: "it's just the command parsed and highlighted") | Done |
| P794 | Proof Markdown view: one new proof view where the agent writes Markdown (tables for data, ` ```mermaid ` blocks for diagrams and basic charts via `xychart-beta`/`pie`); replaces the chart view and its ECharts/vue-echarts dependencies; plan decides whether the diagram view folds into it (owner decision 2026-12-02: simplest way to show data, trust the agent, no invented syntax) | Done |
| P795 Part 1 | Exec card graphics: the typed field list becomes more visual: icons per field and action (resource kind, namespace, image, ports, mounts, env, repo, PR, method, URL), chips and arrows where a value has parts (host to container ports and mounts, key and value env), effect and danger shown by icon and colour, and the Raw command disclosure shows the command formatted (one flag per line, indented) and highlighted, not one wrapped line (owner feedback 2026-12-02 on P793 cards: still a lot of text, hard to follow, wants graphics and icons) | Done |
| P795 Part 2 | Exec card order and dedupe: owner feedback 2026-12-02 on the P795 cards (close, but inconsistent): the actual target comes first (URL, image, PR, resource), then the rest ordered by importance, not argv order (docker: image and command, ports and env, then mounts and minor options last); one fixed rank per field and per flag kind across every binary, set in the `execcmd` tables; no redundant rows (a flag shown once: not both an option pill and a note row, not two rows for `--force`); notes attach to the value or pill they explain; outside-subset command gets the same highlighted, formatted raw view | Done |
| P795 Part 3 | Exec card reading flow: owner feedback 2026-12-02 on the P795 Part 2 cards ("almost perfect"). (1) Explanations take too much space: move them behind a tooltip or to the right of the value, so reading the command never requires reading them. (2) Moving from the first line to the next breaks the reading flow: rework the layout for eye movement (one scan path, aligned columns, fewer jumps). (3) Row titles are hard to read and partly redundant: sharpen or drop them until the card invites reading. Opus plan decides the design with before/after crops on the 18 exec review shots | Done |
| P795 Part 4 | Exec card notes column and labels back: owner feedback 2026-12-02 on the Part 3 cards: "Space and align the explanations in the same column. As now my eye goes over them while reading what the command does. Also the icons are not enough. Bring the labels back." All notes of a card start at one x in a column right of the command with a clear gutter, never right after a value at a ragged position; every row and pill block shows its label as visible text next to its icon. Runs after P798 as the last implementation phase; the non-UI full run started on the Part 3 head reruns on the Part 4 head | Done |
| P796 | Inline blame in review diffs and the ADE Files window: the cursor-line git blame (today only in the repo file view) also shows on the modified side of the diff views (`RepoDiffView`, `RepoMultiDiffView`) and in the ADE task Files window; revision-pinned file tabs blame at their revision; `LocalFileView` stays without blame (files in an imported repo already open as repo-file tabs) (owner request 2026-12-02) | Done |
| P797 | Replace the hand-rolled JSON/XML beautifier (`studio/beautify.ts`, 495 lines, about 20 importers) with a library: the plan measured `js-beautify` and declined it for JSON (corrupts U+2028 in strings, inline arrays, no compact, no validation) and XML; JSON moves to `jsonc-parser` (MIT), the XML scanner stays unless the owner picks `xml-formatter`; big integers and number literals stay byte-identical; JSON detection for the cell editor keeps a strict validator (owner request 2026-12-02, from the feature removal audit, item "Hand-rolled JSON/XML beautifier") | Done |
| P798 | Exec tool text round 3: sharpen the exec tool description, argument texts, grammar block and error and refusal messages so an agent picks the strict subset first, writes valid commands on the first try, declares effect and intent correctly and recovers from a refusal in one step; measured against the P792 baseline with the existing real `claude` exec tests (`bun run test:claude*`), budget tests stay green (owner request 2026-12-02) | Done |
| P799 | Chapter close | Done |

## P769

Agents get one `exec` tool instead of a tool per CLI. Kira never shows the owner a raw shell script:
it parses the command, classifies each binary's effect, and renders a short card ("Delete deployment
api in prod"). Goal of this phase: prove the approach on the two cases the owner doubts, curl and
kubectl, before any module is removed.

Scope:

- Real shell parser (`mvdan.cc/sh`, BSD-3; confirm license and that it is the only new dependency).
  Reject what the parser cannot reduce to a known command list: command substitution, `eval`,
  `source`, redirects to files outside the worktree, background jobs. Pipes and `&&` between known
  read-only commands allowed.
- Per-binary table: parsed argv in, `{effect: read|write|destructive, summary, details}` out. Regexes
  run only on parsed argv tokens, never on the raw string. Unknown binary or flag: refused with a
  message carrying the allowed grammar, unless the agent passes `outsideSubset: true`, which always
  prompts and shows the raw command.
- Agent declares `intent` and `effect`. Kira cross-checks against its own classification; a
  mismatch blocks and is audited.
- Renderers in this phase: `kubectl` (verb and noun grammar; reads `get/describe/logs/top`, writes
  `apply/scale/rollout`, destructive `delete`, `exec` always prompts) and `curl` (method, URL,
  headers, JSON body, auth by named secret; everything else outside the subset).
- Tool description generated from the renderer tables through `llmprompts`, so the supported subset
  and the escape flag are told to the agent without hand-written prose.
- Approval card reuses the shared approval dialog. Audit rows reuse the existing op log; no new store.
- Rules: one engine keyed on the rendered action. curl reuses `apiaccess` deny/allow rules and
  `dbMcp.apiDefault`; kubectl gets a per-cluster permission level for read, write and destructive
  (each allow, ask or deny; default read allow, write ask, destructive ask), and unknown binaries
  follow a default of ask or deny. Rules apply before the prompt; deny never prompts.
- `environmentId` argument for curl so environment variables work like `api_request`.
- Response `select`: optional jq expression (`gojq`, MIT; no env, no `input`, output cap, timeout)
  applied after secret masking; the card shows it as one "Return: ..." line. Non-JSON response with
  `select` is no error: the filter runs on the body as one string and the result states the mode. Size
  cap (2 MiB) applies before the filter; over-cap body keeps its last lines. No scripts in this phase.
- `keep`: optional map of names to jq expressions; each result is stored as a kept secret for later
  `{{secret.NAME}}`, never shown to the agent. Last commit, droppable.
- Keep `kube_read` and `api_request` untouched. Nothing is removed in this phase.
- Deliverable for owner review: screenshots of the same task as `exec` (restricted curl, kubectl) and
  as `api_request` and `kube_read`, back to back, for read, write and refused cases.
- Tests per CLAUDE.md: one scenario as backend flow test and as UI spec split at the IPC boundary.
  Unit tests only for the parser reduction rules and the effect classifier tables.

Out of scope here, owner decides after review: docker, gh, az/aws read-vs-write rule, read-only shell
basics, git through `exec` with audit, dropping the ADE branch tool (about 2,180 Go lines in
`ade/branch{request,rename,change,adopt}.go`, needs a reconcile step for external branch changes),
removing the kube module.

Plan: `plans/P769.md` (Opus), written before implementation.

### Result

`exec` ships behind Settings switch `dbMcp.execTool` (default off, hidden when off, tested). One command
per call: pipes and `&&` are refused for now; the parser keeps the reduction rules and classifier.

- `internal/execcmd`: `mvdan.cc/sh/v3` POSIX parse reduces to literal argv; any expansion, subshell,
  background job, `||`, list, assignment, heredoc, glob, brace list or tilde refuses (not escapable).
  Redirects `>`, `>>`, `<` only inside the symlink-resolved worktree. Renderer tables for `kubectl` and
  `curl` give effect, summary and details; grammar text is generated from them into the `command`
  argument description. Declared effect below Kira's own classification blocks. `outsideSubset` always
  prompts with the raw command; reduction refusals ignore it.
- kubectl runs the real binary (no shell, minimal env, kube module's path and kubeconfig). Reads on a
  cluster with `Mcp.Approval=allow` skip the prompt; write, destructive, `exec` and outside always
  prompt. Op rows are kind `kubernetes`.
- curl runs through `agentapi` (Plan, approval, Send), not real curl; no response review. No
  `environmentId`, so auth works only through kept `{{secret.NAME}}` or `{{plain.x}}` values; env-secret
  `{{token}}` auth is not possible via `exec`. The card never shows argv for curl.
- Approval kind `exec.run`; card `ExecBody.vue` (facts, argv, masked request, raw text when outside).
  `dbaudit` summary keeps intent, effect and outsideSubset, never the raw command.
- Tool-list budget raised by the measured cost of `exec`: 427 tokens (budget 4447).
- Tests: `execcmd` parse and classify unit tests (52), `TestExecToolHiddenWhileOff`, flow `TestExecTool`
  (contract `dbmcp-exec`), UI spec `approvals-exec.spec.ts` on the same contract. Fake `kubectl` persona
  added to the flow harness.
- Screenshots: `bun run screenshots -- execReview` writes 12 crops to `screenshots/crop/` (gitignored,
  not committed): read, write and refused for kubectl and curl, each against `kube_read` or
  `api_request`.
- Not done: audited refused rows for the contract come from hand-built entries in the shot file, not a
  live session-server run; the external helper-token server is never audited.

Iteration 2 (`plans/P769-iter2.md`), 9 commits:

- curl: `exec` applies `apiaccess` deny/allow rules and `dbMcp.apiDefault`; `environmentId` maps to the
  agentapi environment. Allow rule or approval `never` now runs a curl write unasked; owner accepted
  login-then-use under an allow rule.
- kubectl: per-cluster `mcp_exec_read/write/destructive` (allow|prompt|deny, defaults allow/prompt/prompt),
  migration `0115_p769_kube_exec_levels`, cluster dialog "Run with exec". Deny refuses without prompt.
- `dbMcp.execUnknown` ask|deny governs `outsideSubset`; fails closed on an unreadable value.
- `select`: gojq (v0.12.20) restricted runner, no env, `input`/`import`/`halt` refused, 2 s, 64 KiB output,
  1000-byte expression. JSON or text mode with hint; 2 MiB input keeps last lines. Card shows "Return".
- `keep`: map name to jq filter, stored as secret kept variables (max 8, curl 2xx or kubectl exit 0),
  masked from output; card shows "Keeps". kubectl keep values bind to no origin.
- Tool-list budget now 4647 tokens (select and keep descriptions, stock jq patterns).
- Tests: flow `TestExecTool` subtests for each case with contract `dbmcp-exec`; UI specs
  `approvals-exec`, `kubernetes-mcp`; screenshots `exec-review-select`, `exec-review-keep`, rule and level
  refused audit rows, cluster levels dialog.
- Not done: two kube-review visual baselines differ legitimately and need an owner snapshot update;
  wails bindings not regenerated (no wails3 here, untracked); refused-audit rows for rule/level denials are
  hand-built in the shot file, not reachable in the external-session flow.

## P770

Task list border in task colour, selected card white, tinted rows lose the ink stripe.

Plan: `plans/P770.md` (Opus).

### Result

- Task card border uses the task colour (`--band-ink`, `TASK_EDGE`); selected card gets a white border of the same width, so selection does not shift layout.
- Left stripe removed from tinted tree rows (`TreeRow`).
- Visual baselines recorded by CI.

## P771

CLI registry and one rule model for every `exec` tool.

Plan: `plans/P771.md` (Opus).

### Result

- `execcmd` registry (`Register`/`Lookup`/`Entries`): binary, install steps, detection. Settings "Exec" section lists and edits it.
- One rule engine `internal/execrules`: deny > allow > ask > stored default > built-in default. Every `exec` binary uses it.
- Migration 0116 folds API rules and per-cluster levels into rules.

## P772

Git module slimming.

Plan: `plans/P772.md` (Opus).

### Result

- Removed stacks and restack, cherry-pick, revert, reset, global stash, undo slot, sequencer buttons, stash-pop prediction, dead capabilities probe and dead `ui.action` cases. About 17.7k net lines removed.
- Kept `InProgressOperation` and `reclassifyStashPop`.
- Visual baselines for `git-refs-popover` and `git-row-menu` recorded by CI.

## P773

Kubernetes module and `api_request` removed behind a parity gate.

Plan: `plans/P773.md` (Opus).

### Result

- Removed the kubernetes module, cluster browser and `api_request`. About 17.5k net lines removed. Parity matrix green (`plans/P773.md`).
- `exec` gained curl `OPTIONS`, `-L`, `--max-time`, `--max-filesize`, `--data-urlencode`, `-F`; confirm; user inputs; response review (`exec.response`, `dbMcp.execReview`); kubectl contexts, api-resources and secret redaction.
- Migration 0117 moves cluster settings into rules; kubectl reads default to ask.

## P774

`exec` renderers for docker and gh.

Plan: `plans/P774.md` (Opus).

### Result

- `docker` requires `--context`, `gh` requires `-R`. Credential verbs refused.
- Generic `cli()` run path shared by both. Defaults: read allow, write ask, destructive ask.

## P775

Git through `exec`, reconcile, ADE branch tool removed.

Plan: `plans/P775.md` (Opus).

### Result

- `git` in `exec`, always on for task sessions. `merge`, `cherry-pick` and `revert` allowed (owner decision: all common actions); history-rewriting verbs refused.
- Reconcile step picks up external branch changes. ADE branch tools removed (about 7.1k lines). Adopt dropped.

## P776

`exec` runs in the ops panel with a working Stop.

Plan: `plans/P776.md` (Opus).

### Result

- Runs recorded as op rows (category `exec`, kind `binary`).
- Stop kills the process group: SIGTERM, SIGKILL after 2 s. Per-binary time caps in `execcmd/caps.go`.
- Tests: `TestExecStop`, `TestGitExecStop`, UI spec `ops-exec-stop`.
- Known open item: phone has no Stop.

## P777

Lease tool and queues removed.

Plan: `plans/P777.md` (Opus).

### Result

- Removed `lease.acquire`/`lease.release`, Leases tab and chip, delivery plumbing. About 5k lines plus 18.9k golden.
- Migration 0118 drops `ade_lease_queues`; the 0116 to 0118 gap is closed by 0117.

## P778

Owner clarification (2026-12-02): audience is a software engineer, not a layperson. Problem: bash
commands are hard to follow at a glance. Fix: exec cards for docker, kubectl, gh (and git, curl raw
text) show the command formatted and syntax-highlighted like the SQL and API (curl) cards.

- Tokenise and highlight: binary, verb/subcommand, flags, values, paths, secrets/placeholders.
- Break long commands one flag per line with continuation; group flags by role (target/scope,
  behaviour, output).
- Keep labelled facts: effect, target (context/namespace/repo/host), key parameters. Add a short
  engineer-level note where a flag has a consequence (`--force`, `--privileged`, `--rm`, `-v`,
  `--squash`, `--grace-period=0`).
- Reuse the highlighting/formatting building blocks the SQL and API cards use. No new highlighter
  dependency unless none fits; name the requirement if declining the existing one.
- Raw command stays, collapsed by default behind a disclosure on every exec card whose structured
  view is complete (curl included). `outsideSubset` raw cards stay expanded: raw text is the only
  information.

Owner reviews before and after screenshots.

### Result

Exec cards show the command tokenised and highlighted: one flag per line, grouped by role, with a consequence note per flag. Raw bash line sits behind a disclosure (closed by default) on every card with a complete view, curl included; outside-subset cards stay expanded verbatim with scanned notes. Built in `execcmd.ViewOf` from renderer flag tables; tool text and `budget.tsv` unchanged. Visual baselines for exec cards recorded by CI.

## P779

Plan: `plans/P779.md` (Opus).

Owner request 2026-12-02: in the Runs module, pressing the plus button opens a new terminal
directly. Remove the select/picker step there. Keep other entries the picker offered reachable only
if the plan finds a real remaining use (planner decides; default: remove the picker for the plus
button).

### Result

Runs plus opens a new terminal directly; picker removed, tooltip "New terminal".

## P780

Plan: `plans/P780.md` (Opus).

Owner request 2026-12-02: remove faker (fake-data generation: the faker library/dependency and every
feature built on it) from the Studio module and from every other place it is used, except the API
module (HTTP request client), where it stays for now. The plan inventories every use (frontend and
Go, settings, i18n, docs, tests), removes dependencies that become unused, keeps API-module
behaviour intact (with its tests), and drops stored data/settings for removed features only where a
migration is needed (minor-bump rule: no legacy code).

### Result

Studio "Generate data" removed (toolbar wand, chord, dialog, `fakeData/`, store, specs) with the root `@faker-js/faker` dependency. About 2k lines. Faker stays in `packages/api-core` (dynamic values) only; no migration needed. Cell-editor Generate menu kept. Two orphan i18n keys dropped (`common.skip.label`, `studio.grid.previewCommand.title`).

## P781

Plan: `plans/P781.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Remove the HTTP request timing timeline: `httpclient/timeline.go`, `TimelinePane.vue` and their tests; keep total duration (audit A13).

### Result

HTTP response Timeline pane removed (`timeline.go`, `TimelinePane.vue`, specs); total duration and redirect caption stay as text. Slim `hops.go` keeps redirect and per-hop cookie capture. Migration 0119 moves saved tabs off the Timeline pane. About 1.5k lines removed. Baseline `http-request-view-at-rest` recorded by CI.

## P782

Plan: `plans/P782.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Cookie jar: swap the forked `httpclient/cookiejar` for stdlib `net/http/cookiejar`, drop `Entries`/`Delete` and the cookie inspector pane; keep clear-jar and the disable-cookie-jar setting (audit A9, simplify).

### Result

Forked `httpclient/cookiejar` and the Cookies inspector panes deleted; stdlib `net/http/cookiejar` with `publicsuffix.List`. `hops.go` is redirects only (no httptrace, no mutex); `Response.SentCookies/ReceivedCookies`, bridge `Cookies`/`DeleteCookie` and cookie masking removed. Clear cookie jar button (TanStack `useMutation`, confirm dialog) in request Settings. Migration `0120` moves saved tabs off Cookies panes. Race, bridge, storage, httpflow and coverage tests, golangci-lint, lint, typecheck, 2068 unit tests, 89 UI specs pass. `http-request-view-at-rest` baseline re-recorded by PR CI.

## P783

Plan: `plans/P783.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. EXPLAIN plans: drop the TypeScript plan parsers (`planParsers/*`, `plan.ts`, `planIssues.ts`, composer in `explain.ts`) and render plans from Go `queryplan` through one bridge call; move fixtures to `queryplan/testdata/` (audit A11, merge into Go).

### Result

Go `queryplan` is the one EXPLAIN normalizer. `ConsoleService.Explain` (`bridge/console.go`) serves plans to the console; TS parsers, `plan.ts`, `planModel.ts`, `planIssues.ts`, `loader.ts` and 23 catalog keys deleted. Fixtures moved to `queryplan/testdata` (28 pairs, 8 generated from the TS parser first; no parity gap). New flow test `console_explain_test.go` + contract `studio-console-explain.json`; UI specs replay it. Typecheck, lint, knip, 1107 unit tests, targeted flow and 65 UI specs pass.

## P784

Plan: `plans/P784.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Remove `scripts/docshistory`, the legacy history renderer, with its docs references and tests (audit D6); chapter close stays hand-written.

### Result

`scripts/docshistory` removed (2.7k lines) with its gitignore and biome entries; CLAUDE.md close procedure and DEV_ENVIRONMENT adjusted. `internal/textloss` kept (`promptsizes` uses it). `docs/HISTORY.md` untouched.

## P785

Plan: `plans/P785.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Remove mutation testing tooling and its docs, scripts, config and CI wiring (audit D17).

### Result

Mutation testing tooling removed (`scripts/mutation`, `tools/mutation`, DEV_ENVIRONMENT section, biome entry); about 1.2k lines.

## P786

Plan: `plans/P786.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. CLI discovery: merge the three near-duplicate probe stacks (`gitclient/discovery.go`, `githost/github/discovery.go`, `githost/azure/discovery.go`, plus similar runners) into one generic CLI-probe helper, keeping per-CLI behaviour (Xcode shim gate for git, per-org auth for az) (audit C10, simplify).

### Result

New `internal/cliprobe` (`Clock`, `Locator`, `PathLocator`, `HomebrewPaths`, `Cache[V]`, `Step`, version parse/compare). git, gh and az discovery build on it; one `Locate(configured)` signature; git darwin shim gate kept in `darwinLocator`. Deleted `gitclient/clock.go`, `gitclient/client.go` and gh/az duplicate locators, clocks, caches. G5 scope includes `cliprobe`. `golangci-lint` 0 issues, plan Go tests (702) and `bun run lint` pass.

## P787

Plan: `plans/P787.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. ADE archived tasks: drop the bespoke `AdeArchivedPanel` and render archived tasks in the regular panel in readonly mode; shrink the backend archived read (PR snapshot, stored comment listing) accordingly (audit F13, simplify).

### Result

`AdeArchivedPanel` deleted: `AdeTaskPanel` renders archived tasks readonly (Details, Sessions, Restore; title prefers task title). Backend `ArchivedTask` shrunk to task, archivedAt and branch rows; `cr_*` and `review_comments` snapshots stay (Details offline PR, Restore). Archived review-comment listing dropped. `check-ui-primitives.sh` panel list and U214 exemption updated. Lint, knip, build, `golangci-lint`, adeflow/mobileflow tests and 12 UI specs (118 tests) pass.

## P788

Plan: `plans/P788.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Commit search: one engine instead of JS plus Go RE2 dialect translation; drop `gitsearch` dialect/literal translation, the differential runner and their tests; the plan names the engine and checks its license (audit G11, simplify).

### Result

Commit search runs one dialect: Go scan matches through `regexp2/v2` ECMAScript mode; dialect translator, differential runner, conformance spec/fixture and `search.run` `unsupportedPattern` result deleted (client maps `invalidPattern`). Per-record deadline via `setTimeout` before spawn; matcher error ends scan `Complete=false`. New `TestCompile_ECMAScriptDialect`, flow `regex dialect` subtest, UI lookaround spec. go test -race (219), golangci-lint, lint, knip, 783 package tests, search UI specs pass.

## P789

Plan: `plans/P789.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Remove the dotenv bulk variables editor: `packages/api-core` `dotenv.ts`, `BulkVariablesEditor`, Go `VariablesRepo.ApplyBulk`, partial `variablesForm.ts` and tests (audit G13).

### Result

Dotenv bulk variables editor removed (`dotenv.ts`, `BulkVariablesEditor.vue`, spec, dead Go `VariableBulk*` types, menu item and Variables section; collection file keeps its one-tab YAML strip). typecheck, lint, knip, build, 1346 unit tests, apiflow variables tests, golangci-lint and 22 UI specs pass (earlier 7 failures were a `build` instead of `build:test` run, rerun green).

## P790

Plan: `plans/P790.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Remove the Docker image registry link: Go `imageregistry.go`, `registry.go`, UI lines and tests (audit G15).

### Result

Docker image registry link removed: both buttons, `imageregistry.go`/`registry.go`, docs; consistency test retargeted to the exec docs link (same `LinkService.OpenExternal` rejection assertion). Go, lint, knip, typecheck, 101 Go tests and 22 UI specs pass.

## P791

Plan: `plans/P791.md` (Opus).

Owner mark 2026-12-02 in the feature removal audit. Two-app seam leftovers in `packages/workbench` and `packages/shared`: collapse factory indirection kept for a second app (optional context fields, `createCoreControl`, `createTerminalsStore`, `createCustomScriptsStore`); keep `createTabsStore` (two instances). The plan measures first and names every collapse (audit G18, simplify).

### Result

Two-app seam leftovers removed: always-on automations context flags dropped; core bridge control (`createCoreControl`) moved into `apps/kira-space/frontend/src/bridge/coreControl.ts`; custom scripts and single-instance stores (settings, layout, mode, keepAwake, appMetrics, terminal tabs) moved to `apps/kira-space/frontend/src/state/`; stale two-app comments and ARCHITECTURE lines fixed. `createTerminalsStore` and `createTabsStore` stay. Net -673 lines (100 files). typecheck, lint, knip, golangci-lint, 2022 unit tests and 76 UI specs pass.

## P792

Plan: `plans/P792.md` (Opus).

Owner feedback 2026-12-02 on P778 cards: highlighting is a big improvement, but the same info shows twice (headline summary, detail rows, structured command), and the exec tool should behave like the SQL tool, as if no bash is behind it. Decisions: command string stays; strict accepted subset of verbs, flags and value shapes per binary; outside-subset still asks with the raw card, but the tool text instructs the agent to always prefer the accepted subset and resort to raw only when really necessary; keep only a one-line agent reason (no agent-written description beyond it); drop the duplicated summary rows. Plan decides the card layout, how the subset is stated in the tool text (budget.tsv changes deliberately), and which ambiguous inputs move outside the subset.

### Result

Exec accepts a strict registry subset: one flag per word (no clusters), repeated flags refused unless table-marked, required flags as `Verb.Need`, no `Hide`, git flag tables as data, pipes/`&&`/stdin refused at parse. Card is one typed view (target, effect badge with facts, one agent reason, command view with raw disclosure); `Summary`/`Details` rows deleted from the wire (payload `stage` + `facts`). Tool text tells the agent to prefer the grammar and use raw (`outsideSubset` + `intent`) only when necessary. `TestGrammarBudget` caps the grammar (5550 runes); tool-list token budget 4151 to 5075. Golangci-lint, lint, typecheck, execcmd/dbmcp/llmprompts tests, dbmcpflow/adeflow, 65 UI specs, 19 execReview screenshots and the real `claude` TestExec run pass. `TestSelectRestrictions/memory` flaky, handled in the full run. Visual baselines re-recorded by PR CI.

Review round 1 fixes: kubectl Secret output is redacted on every exit code (stdout withheld when it does not parse); raw `outsideSubset` commands of a registered binary obey deny rules and the docker context check (verb and target read lexically, an unreadable target counts as every target); git and curl honor `> FILE` through `execcmd.ApplyRedirect` (the one redirect writer; a failed write, a cut or a binary body is an error); the parser refuses more than one redirect; git honors `confirm`; `push --delete` of a reserved branch is refused; git reads skip the reconcile pass; the git gate test asserts Kira's own refusal text.

Review round 2 fixes (R1 to R9, all real): a redirect never lands on `.git` or a file the sandbox denies; raw gh targets are `HOST/OWNER/REPO`; kubectl and docker override flags make the target unreadable and an unknown-arity flag before the verb makes the verb unknown; docker `-c` after the verb is no context; `git push` reads `refs/heads/` and `heads/` names; a redirect file is written only after the review hold releases the result; git exec keeps a 2 MiB stdout tail; select or keep with a redirect is refused on every table path; withheld secret output and the curl raw refusal say so.

## P793

Plan: `plans/P793.md` (Opus).

Owner feedback 2026-12-02 on the P792 cards: the card is still the parsed command highlighted; it should look like the SQL card, as if no shell is behind it. Direction: the card body is a labelled field list built from `execcmd.ViewOf` tokens (roles: action, resource, scope, value, body, flag note), one field per concern, values highlighted by type; no flags, line continuations or `kubectl`/`docker` word as the view; the highlighted command remains only inside the Raw command disclosure. Plan decides the field set per verb, wording, how flag notes and secrets/masks show, and reuses P778 tokens; contracts and screenshots update.

### Result

Exec approval card is a typed field list built in Go (`execcmd.View.Fields`: action, positionals, flags by concern; context/repo header-only; CLI name as header chip); `ExecFields.vue` replaces `ExecCommandView.vue`; tokens slimmed to text, kind, join; highlighted command only under Raw command; credential-like `K=V` masked; outside-subset keeps verbatim command with notes. Field id travels as `field` (contract fixtures mask `id`). 21 contracts regenerated. golangci-lint, lint, knip, typecheck, execcmd/dbmcp/llmprompts, adeflow and 50 UI specs pass; all six cards viewed. `TestDbMcpEngineQueryScript` (complete-gated) failed outside exec; handled in a separate root-cause pass. Visual baselines re-recorded by PR CI.

## P794

Plan: `plans/P794.md` (Opus).

Owner decision 2026-12-02: proof charts are a weak proof and heavy; the owner trusts the agent and wants the simplest way to show data, sometimes a chart or illustration, covering Mermaid too. Direction: a Markdown proof view rendered with `markdown-it` (already a dependency) and the hardened Mermaid renderer (`diagramRender.ts`); Markdown tables carry data; `mermaid` fences carry diagrams and charts (`xychart-beta` bar/line, `pie`, no scatter or time axis); remove the chart view (`proof/chart.go`, `ProofChart.vue`, `chartOption.ts`, `charts/`, ECharts, vue-echarts) with a migration for stored chart steps; image view stays. No agent-number validation (owner accepts). Plan decides migration of existing chart/diagram steps, the tool text for proof steps, sanitisation rules for Markdown, limits, and tests.

### Result

Proof `markdown` view replaces chart and diagram (goldmark validates: no raw HTML, images or links; mermaid fences incl. `pie`, `xychart-beta`, `xychart`; caps 60,000 bytes, 2,000 lines, 8 blocks per step). Migration 0121 turns stored chart steps into a GFM table (max 1,000 rows) and diagram steps into a mermaid fence; chart view state dropped. `proof/chart.go`, `ProofChart.vue`, `chartOption.ts`, `studio/charts/`, ECharts and vue-echarts removed; `markdownRender.ts` and `ProofMarkdown.vue` render via markdown-it and the hardened Mermaid renderer. Old `proof.md` files with `view: chart|diagram` are refused with a removed-view message on re-read. 746 Go tests, adeflow, 54 UI specs, real `claude` proof tests pass; `TestDetailsBenchFrozenServes` stub fixed. Visual baselines (`proof-markdown-pie.png` and others) recorded by PR CI. Open: framed marketing crop clips the lower chart (cosmetic); a flaky `TestReviewUncommittedOnly` contract drift seen once under load, passed on rerun.

## P795

Plan: `plans/P795.md` (Opus).

Owner feedback 2026-12-02 on the P793 cards: much better, but still a lot of text and hard to follow; make it graphical with icons. Also the Raw command disclosure should be formatted and highlighted, not one wrapped line. Plan decides the icon set (Codicons already in use), per-field visuals (value chips, arrows for host to container, key and value pills), danger and effect treatment, spacing and density, how it stays accessible (labels remain text for screen readers), the multi-line raw formatting rule per binary, tests and screenshots.

### Result

Exec card is graphical: headline with action icon and positional chips; labelled rows with one tone-coloured icon each (`execGlyphs.ts` maps by field id, action word and kubectl kind); `ExecValue.vue` draws arrows for mounts and ports with a lock (read-only) or unlock (read-write), `KEY = value` pills, kubectl kind badges, HTTP method chips, `#12` numbers; flag booleans become an Options row of pills; notes are icon-led hints by tone (`TONE_GLYPH` replaces `RISK_GLYPH`). Go adds `Field.Group`, `Field.Shape` (`ShapePort`, `ShapeKind`), `FieldValue.Tone`, `Note.Tone`, `Token.Wrap` (set in `markWraps()` once the walk ends; replaces `builder.elem` join argument). Raw command is multi-line, one flag per line with `\` ends, highlighted, with `CopyIconButton` (VueUse `useClipboard` declined: it swallows a rejected write). Outside-subset stays verbatim. 22 contracts regenerated; 229 execcmd and dbmcp tests, flow tests, 51 UI specs, lint, typecheck, knip pass; 13 crops viewed. Visual baselines recorded by PR CI.

## P795 Part 2

Plan: `plans/P795-part2.md` (Opus).

Owner feedback 2026-12-02 on the landed P795 cards: overall close, but (1) inconsistent order: the first thing must be the actual target (URL, image, PR, resource), then the main command, then flags and options by importance (docker volumes are minor and must not come first); (2) redundant rows (git `--force` appears twice; an option pill repeats as a note row); (3) the outside-subset raw command is one plain line. Plan decides the importance model (a rank per field and flag kind in the `execcmd` tables, not argv order), the merge of pills and notes into one element, per-binary order for curl, kubectl, docker, gh and git, and the screenshot set to review.

### Result

Rank bands order every card: action, subject, target, input, effect, environment, storage, output, misc (`Flag.Rank`, `Field.Group`); sort key is band, valued before valueless, then table order. The card renders in wire order, never sorted; pill blocks per band carry inline hints; mounts show an `ro`/`rw` badge. One note per fact (R1-R5), repeated notes blanked in `fieldBuilder.add`. Outside-subset commands get a formatted, highlighted view (`OutsideView`, `Plan.View`, `execPayload.view`, `ExecRawLines`); copy writes `payload.raw`. gh api uses `-X GET` (grammar refuses `--paginate` otherwise). Contracts regenerated and reviewed; flow `cardOrder*` checks and UI `approvals-exec-order.spec.ts` assert the same order. Crops viewed: docker run (and raw), docker rm force, gh merge, gh api, kubectl get, kubectl write, git remove raw, kubectl outside notes, curl write raw. Two races found under load and fixed in their own commits: debounced reconcile ran git on a bare context (module `app` rows; now `b.ctx`), and adeflow contracts captured before task status and the rebase check settled. adeflow full run twice green with `-timeout 40m`.

## P795 Part 3

Plan: `plans/P795-part3.md` (Opus).

Owner feedback 2026-12-02 after the Part 2 cards: almost perfect, three improvements: explanations out of the reading path (tooltip or right column), a first-line-to-next-line reading flow that is easy on the eyes, and readable, non-redundant row titles. Plan inspects the current cards (`ExecFields.vue`, `ExecValue.vue`, `ExecRawCommand.vue`, `execGlyphs.ts`, notes in `execcmd/notes.go`) and the 18 crops. Runs before the P798 text bench so the two do not edit the same card text; note texts that P798 shortens are shown through the new tooltip. Owner addition 2026-12-02: each flag note sits inline next to its flag (pill, value or raw token) on the same line, never on a new line below; a note that cannot be attached to its flag stays in a fallback row.

### Result

One grid (`KeyValueList`): key column (caption, icon) and one value column that every line starts in, headline verb and raw toggle included. Each note sits on its flag's line right after the value or pill (`ExecNote`: muted text, tone on the glyph; below the `@xl` container width a popover trigger, `exec-approval-note-trigger`). Pill band labels and self-evident captions (`captioned`) are `sr-only`; the key icon of a self-evident field has a tooltip. Raw command is a link toggle in the Details look, in the `ExecFields` slot. curl header drops the host equal to the target name. Outside notes carry `Note.Arg` (flag as written, outside notes only); `attachNotes` puts each on the raw line holding that flag token, the Flag notes row keeps only unattachable ones. `TestNotesHaveField`, `TestOutsideNotes` (Arg), `TestExecTool` outsideNotes asserts each arg and flag token. Checks: 233 Go tests (`execcmd`, `dbmcp`, budget tests included), flow `dbmcpflow` and `adeflow` exec tests, `lint:go`, `bun run lint`, typecheck; UI: 122 exec, approvals and e2e exec specs pass, 13 of them the new `approvals-exec-layout.spec.ts`. 20 crops viewed in `scratchpad/p795c/`, new `exec-review-docker-run-narrow` and `exec-review-outside-short-flag`; stale P798 refusal strings in `execReview.shot.ts` refreshed.

Deviations: scenario `outsideShortFlag` lives in `dbmcp-exec-cli` as `docker rm -f --privileged web` (note `--force`, arg `-f`): `git push -f` is unreachable by flow, since a git session refuses `outsideSubset` and a pipe is not escapable, so `TestOutsideNotes` pins the git `-f` arg. Headline action icon hangs in the key column through an absolute icon (keeps `-field-action` holding icon and verb), key gap is `KeyValueList`'s `gap-x-3` (U113 forbids a class override), `font-medium` for the verb (U11). Defaults taken: long note wraps under itself, curl request box unchanged (follow-up), destructive notes muted. Visual baselines: PR CI.

## P795 Part 4

Plan: `plans/P795-part4.md` (Opus).

Owner feedback 2026-12-02 on the Part 3 crops (`scratchpad/p795c/`): "Space and align the explanations in the same column. As now my eye goes over them while reading what the command does. Also the icons are not enough. Bring the labels back." Plan puts every note of a card in one aligned notes column right of the command (three-column grid: label and icon, command, notes; narrow cards keep popover triggers in one column), brings back visible captions for every row and pill block, and leaves Go, wire and note text unchanged. Last implementation phase: added after P798 landed, so the chapter's non-UI full run, started on the Part 3 head, reruns on the Part 4 head before the owner sees the crops.

### Result

Frontend only; no Go, wire or note text change. `KeyValueList` gets `columns: 'annotated'` (key, command sized to the widest value line, notes `minmax(14rem,1fr)`; `@max-xl` narrow variant with an `auto` triggers column). `ExecFields` uses it: lines are subgrids (testid `-line`), every note starts at one x with a 28px gutter right of the widest value; every row and pill block shows its caption (`captioned`, `SELF_EVIDENT`, tooltip removed); icon slots `w-4` so captions end at one x and icons centre on one x with the headline icon (`mr-3`). Pill-block `dt` is `h-control-sm` and centred so its caption aligns with the first pill (found in the crops: the badge baseline sat on the icon). `ExecNote` roots take `col-start-2`; `ExecRawLines` grids into command and notes columns when notes exist, one full-width column otherwise. Layout spec rewritten (one notes edge, gutter >= 24, notes width >= 223, visible captions equal `dt` texts, caption and icon alignment, narrow trigger column; tooltip test deleted). `docs/ARCHITECTURE.md` exec card paragraph rewritten.

Checks: typecheck, `bun run lint` (0 errors), `build`, `build:test` green. UI specs `approvals-exec*`, `approvals-sections`, `approvals-alignment`, `ade-v2-git-exec`, `console-explain`: 102 passed. All 27 `exec-review-*` crops from `bun run screenshots -- execReview --workers=1` viewed (`scratchpad/p795d/`). Non-UI full run reruns on this head (orchestrator).

## P796

Plan: `plans/P796.md` (Opus).

Owner request 2026-12-02: inline blame is only in `RepoFileView`; add it where the owner reads code: review diff views and local file view. Same setting (Appearance, Inline blame), same hover, status bar item and reveal action. Plan decides which side of a diff carries blame (modified side; blame of the review target revision), behaviour for deleted or untracked files, local files outside a repo (no blame), reuse of `useInlineBlame`, tests.

### Result

Inline blame also shows on the modified side of the diff views (`RepoDiffView`, every `RepoMultiDiffView` section) and in the ADE task Files window; revision-pinned file tabs blame at their revision. `blame.line` takes an optional `rev` (`validRefArg`; a `-x` rev answers `E_CONTRACT`); new `AdeTaskService.TaskFileBlame` blames a task worktree file, committed or uncommitted. `views/repo/blameSource.ts` gives the controller a git or task source; `useInlineBlame` claims the status bar on focus. Original side, deleted-file view and untracked files show none; `LocalFileView` stays without blame. Pre-existing bug fixed: the annotation never rendered (Monaco 0.57 drops injected text on an empty range without `showIfCollapsed`); new specs assert the text. Flow tests `TestBlameLineAtRevision`, `TestTaskFileBlame`, `TestTaskFileBlameMainWorktree`; 162 UI specs, 542 scoped Go tests, lint, typecheck, knip pass. Open: `space-files.shot.ts` not checked for a missing `adeTaskFileBlame` mock answer (silent miss).

## P797

Plan: `plans/P797.md` (Opus).

Owner request 2026-12-02: do the audit item "Hand-rolled JSON/XML beautifier". Source: feature removal audit (private artifact https://claude.ai/artifact/UZak3BgNsrA8xchMWK1oka), item "Hand-rolled JSON/XML beautifier". Audit notes: `scanJson` doubles as the is-JSON detector for `celleditor/detect.ts` and must stay strict; `js-beautify` 2.0.3 is token-based, so number literals pass verbatim, and `html_beautify` covers XML. Plan must verify byte-identical output on the existing cases (big integers, empty containers, nesting depth, comments, CDATA, error positions in the beautify i18n errors) before deleting the hand-rolled code, and decide what happens to error messages and `beautify-depth.spec.ts` (keep tests that guard real behaviour). Decline `js-beautify` only against a named requirement it cannot meet.

### Result

JSON goes through `jsonc-parser` 3.3.1, XML/HTML through `htmlparser2` 12.0.0 (both exact-pinned, MIT) plus glue that keeps every source slice, refuses malformed input with the 10 keyed errors and caps depth at 1000. `js-beautify` declined for both (plan D2, D5). `beautify.ts` 495 to 328 lines; `rawTree.ts` trimmed to the shell grammar (`errorKind`, `allowTrailingComma` gone); types `BeautifyMode`, `CatalogReason`, `BeautifyResult` live in `beautify.ts`. i18n keys unchanged (`check-catalog --unused` green). Golden corpus `tests/unit/studio/testdata/beautify/` plus `beautify-lossless.spec.ts` (golden and seeded fuzz) captured from the old code first; only the plan's expected diffs moved: 4 JSON error offsets to token start (`"x<TAB>y"`, `{"a":"\x"}`, `{"a":1e}`, `[1.]`) and `<!x>` to `malformedTag`. Fuzz deviation: XML fuzz seeds skip the `\uFEFF` input (old `trim()` strips BOM text the whitespace test keeps, so output is not a fixed point; byte-compatible, pre-existing). `SyntaxKind` is an ambient const enum, rejected under `verbatimModuleSyntax`: three numeric kind constants in `beautify.ts`. Checks: typecheck, lint, knip, 841 studio unit tests pass; targeted UI `cell-editor`, `grpc-request`, `http-request`, `http-request-body`: 48 passed. Bundle: `recognizeSelfClosing` and `jsonc` code in the parse worker chunk (615 KB) and the main-side chunks. Perf probe (`parse-callers` `pure-fns`, ms, median of 3, machine load1 about 17, integer ms so noisy) before to after: `6.detectAndBeautify` json 256KB 24 to 24, xml 31 to 38; `7.detectFormat` json 64KB 4 to 4, xml 5 to 8; `7.validateFormat` json 1 to 1, xml 3 to 4; `7.beautifyFor` json 2 to 5, xml 3 to 7; `11.beautifyJson` 64KB 0 to 1. Plan sets no regression bound; xml and small json calls are a few ms slower under load, within noise of the load. Chunks (raw bytes) before to after: `index` 2712909 to 2712977, `parse.worker` 553010 to 615140 (+62 KB, libraries are bundled in the worker; `recognizeSelfClosing` and `jsonc-parser` code sit in the worker and `transport` chunks).

## P798

Plan: `plans/P798.md` (Opus).

Owner request 2026-12-02: another round on the exec tool prompts. Round 1 and 2 landed in P792 and earlier chapters. Plan reads the current text (`internal/llmprompts/registry.go` `DbmcpToolExec`, `execcmd.Grammar()`, refusal strings in `dbmcp/exec_tools.go` and `execcmd`), runs the real `claude` exec tests to find where agents stumble (wrong flags, falling to outside-subset, wrong effect, retry loops after a refusal), fixes text only, keeps `TestGrammarBudget` and `toollist_budget_test.go` green, and records before and after pass counts. Runs after P795 because that phase changes `execcmd` view code and not the text. Owner constraint 2026-12-02: every description stays efficient and concise: no repetition between description, argument texts, grammar block and error strings, nothing confusing or contradictory, yet enough detail that the agent never has to guess (units, defaults, formats, when to use which argument, what a refusal means and the next step). Each string says a fact once, in the place the agent reads first; bytes saved are kept, not spent.

### Result

Exec text deduped across description, argument texts, grammar notes and refusals; verified with the real `claude` bench (`TestBenchExecText`, `bun run test:claude:exec`, 13 scenarios x 3 reps, haiku). Baseline and after in `plans/P798-bench.md`.

Bench before and after: ok 39 and 39 of 39, first try 39 and 38, one-step recovery 0/0 and 1/1, loops 0 and 0, outsideSubset misses 0 and 0, effect correct 39 and 39, args correct 39 and 38, spend 0.1616 and 0.1660 USD. Real-claude suites green: `test:claude:db` 16 of 16 (0.0905 USD), `TestAdeGitExec` pass (0.0133 USD); total spend under the 4 USD ceiling.

Sizes before and after (runes): description 172 to 141, command 320 to 307, intent 77 to 31, effect 75 to 68, environmentId 36 to 33, review 75 to 67, outsideSubset 180 to 173; grammar 5540 to 5468; tool list 5075 to 5019 tokens. Budgets lowered to match (`budget.tsv`, `grammarBudget`, `toolListTokenBudget`). Contracts unchanged.

Kept: C1 to C6, C8, C10; escapable refusals now give cause, the refused verb's form (`Refusal.Form`) and next step; unknown binary lists the supported ones; effect mismatch names the fix; pipe refusal names `select`; kubectl `config takes no --context`; stale `kubectl or curl` review text and `shows the user each flag` removed. Bench-driven fixes: `outsideSubset` leads with its test (S4 regressed 2 of 3 with dedupe only, 6 of 6 after), `command` points at `select` (S12 regressed, 7 of 12 after). Not landed: C7 and C9 (not observed at baseline), C11 beyond the S4 reword.

Deviations: kubectl `guessVerb` so a flag-scan failure still quotes the verb form; dead-end `ask the user to stop it` cut from the time-cap text; `dbmcp_test.go` retry fix (a keep-secret refusal at baseline); `gitexec_test.go` logs refusals for the bench count; ARCHITECTURE bullet; the pipe refusal pointer to `select` also shows in git-only sessions where `select` is not offered. `tests/screenshots/studio/execReview.shot.ts` keeps hand-written stale strings (frontend, out of scope). `StudioMcp` `exec_curl` flake (`{{env.base_url}}` guess) is pre-existing, 2 of 24 old text and 3 of 24 new.

## P799

Chapter close by hand, no plan file.

### Result

Sanity run before the close (round 2 fixes landed after the last full run): `GOFLAGS=-timeout=30m go test ./internal/flows/...` all packages ok on the first run, so the earlier bare FAIL did not recur; `bun run lint:go` 0 issues, `bun run typecheck`, `bun run lint`, `bun run lint:dead` green. No fixes needed. Code review: round 1 8 findings, round 2 9 findings, all fixed in-chapter. Block appended to `docs/history/07-v0.3.15.md` or its successor, `docs/v0.3.28/` removed.

## Full run

Non-UI full run on head `32052ef30` (P795 Part 4), after bindings and `bun run build`. UI suites and real `claude` tests not run.

Green: `GOFLAGS=-timeout=30m go test ./...` (147 packages ok, 73 without tests), `bun run typecheck`, `bun run lint` (biome, lint:rules), `bun run lint:go` (0 issues), `bun run lint:dead` (knip), `bun run test:unit` (1988 pass: unit, api-core, git, workbench, docker-ui, theme, copy, conventions, site scripts), `bun run test:flows` and `bun run test:flows:complete` (29 packages each, Docker images local).

Failures and fixes (each one commit):

- `TestExecStop/time_cap` (dbmcpflow): 180 ms cap fired before the fake `kubectl` printed under load (failed in the parallel full run, passed alone). Scale raised to 0.001 (1.8 s). Rerun x3 green.
- `TestOpsLogAndCancel/cancel_a_slow_fetch` (appflow, complete mode only): ran 20 min then hit the test timeout. A cancel landing before the fetch spawn returned `E_INTERNAL: context canceled` from `RunRemote` instead of a `Cancelled` result, and the test goroutine used `MustRequest`, whose `Fatalf` ended it without sending, so the test blocked on its channel. `runFetch` now reports a pre-spawn cancel as `Cancelled`; the test goroutine returns the request error. Reproduced 4 of 150 before, 200 of 200 green after; gitsession and gitrpc packages green.

Second full run on the new head after both fixes: all commands above green, no failures.
