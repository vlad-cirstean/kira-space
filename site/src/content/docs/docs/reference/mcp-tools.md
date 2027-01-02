---
title: MCP tools
description: Every tool each Kira MCP server offers, with its arguments.
sources:
  - internal/llmprompts/registry.go
  - apps/kira-space/internal/dbmcp/server.go
  - apps/kira-space-gpui/crates/kira-svc-agentmcp/src
  - apps/kira-space-gpui/crates/kira-svc-agents/src/claude/install.rs
sidebar:
  order: 3
---

Tool descriptions are editable defaults. See [Prompts](../prompts/).

## Studio MCP server (Studio modules)

Server name `kira-studio`. Workflow steps with `db_mcp` reach the same tools as `kira-studio-session`. See [Studio MCP server](../../studio/database-mcp/).

- `list`: what the AI client may use. Argument `what`, any of `connections`, `clusters`, `environments`, `scripts`, `temp` (default: all it can see). A connection shows its kind, status, `access` summary and `enforcement`. It also shows `review` (modes whose results you review) and `timeoutSeconds`. `expensiveRows` appears only when the expensive-query check is on. `tables` is the only tables browsing may read. The rest: `maskedColumns`, `withheldColumns` and what it `can` do. Clusters, API environments and exposed scripts list the same way. `temp` lists temporary variables by name, never by value. Nothing here is gated by read mode. Table limits and masking apply to browsing only: `list`, `describe` and `browse_table`. `run_query` follows the connection's read, write and DDL settings, unchecked and unmasked.
- `describe`: columns, primary key, foreign keys, indexes and row estimate of a table or view. On a database or schema path it returns the columns of every table and view in one call. Arguments: `connectionId`, `path`, `refresh`.
- `browse_table`: read rows of one table, view or MongoDB collection without writing SQL. Use it for every plain read: rows, counts and pages. Arguments: `connectionId`, `path`, `columns`, `filters` (`eq`, `ne`, `lt`, `lte`, `gt`, `gte`, `like`, `in`, `isNull`, `notNull`), `order`, `limit`, `offset`, `count`, `exemption`, `confirm`. `count: true` returns the number of matching rows instead of rows and takes filters only. Pages: while `hasMore` is true, pass `nextOffset` back as `offset`, up to offset 100000. The table's key is appended to the order so pages do not overlap; `stableOrder` is false when the table has no usable key. Masked columns take only `isNull` and `notNull` filters and no sort. Withheld columns come back in `withheldColumns`. On a masked connection, JSON, array and other nested columns are left out and named in `note`, and views are refused. A browse runs the same expensive-query check as `run_query`. A plan estimating at least `rowsThreshold` rows is refused. The refusal advises filtering or ordering on an indexed column, or reducing scope. Engines with no row estimate (SQLite) skip the check. On MongoDB, `columns`, `filters` and `order` take dotted field paths, and the result holds documents. Masked documents that are too large or unreadable are withheld and counted in `withheldDocuments`. A masked connection sorts by `_id` only. It does not sort at all when a mask rule names `_id` or a plain field name, since `_id` may hold that field. Not available on Redis, Kafka, S3 or SQS.
- `run_query`: not for plain row reads: use `browse_table`. One statement per call. Arguments: `connectionId`, `sql`, `path`, `mode` (`read`, `write` or `ddl`, required), `maxRows` (default 100, maximum 2000), `explain`, `includeRaw`, `exemption`, `confirm`. With `explain: true` it plans one SELECT or WITH statement without running it. That needs mode `read`. MongoDB, Redis, Kafka, S3 and SQS have no plans. `includeRaw` adds the raw plan. Its results are not limited to listed tables, column-reviewed or masked.
- `exemption` on `run_query` and `browse_table`: after a limit refusal, ask the user to lift that limit for this exact call. Fields `id` and `reason`. The id works once and expires in 10 minutes. A statement that runs past the connection's statement timeout is stopped and refused the same way. So is a SELECT or WITH whose query plan estimates at least `rowsThreshold` rows read; `run_query` with `explain` shows which scan.
- `confirm` on `run_query`, `browse_table`, `run_script` and `exec` (not git): ask the user to approve it even when the settings allow it, for a sensitive action. One sentence, at most 300 characters; the dialog shows it. It never lifts a refusal: a denied mode, limit or rule still refuses first.
- `operations`: running database and script work. Argument `cancel` (an `opId` from the list) stops one.
- `run_script`: run a script the user exposed. Arguments: `scriptId`, `params`, `waitSeconds`, `confirm`. Returns state, exit code and, once the run ends, the last 50 output lines. A script with `mode: long` returns at once and keeps running; stop it with `operations`. With `runId` (and `waitSeconds`, `from`, `lines`, `contains`) it reads a past run's state and stored output instead.
- `exec`: run one command of `curl`, `kubectl`, `docker`, `gh` or, in a task session, `git` (off by default; Settings, Studio MCP, Exec). Kira parses the command, shows what it does and decides allow, ask or deny by your rules. Arguments: `command`, `intent`, `effect`, `environmentId` (curl), `select`, `keep`, `inputs`, `confirm`, `review`, `outsideSubset`. `effect` is `read`, `write` or `destructive`. `select` is a jq filter on the result. `keep` stores filter results as temporary secrets. `inputs` names values you type in the approval. `git` takes none of `effect`, `select`, `keep`, `inputs`, `confirm` or `review`. It covers commands that reach a remote. It passes any flag but a few.

## Agent tools (Kira Space)

Server name `kira-space`. A session on a task has `state`. A smart script run has `finish_step`. See [Agents](../../space/agents/).

Files in the task folder need no tool: Kira watches the folder and applies saves, such as the handover draft, notes, links and proofs. Every save lands as written, another agent's note, link or proof included. See [Proof](../../space/proof/).

- `state`: ask Kira for something, or finish the step. Arguments: `action` and `args`. Every reply lists items, each with a status. Statuses: `done`, `pending` (awaiting the user), `waiting` (Kira is working), `denied`, `failed` and `invalid` (the call is wrong; the item shows a fixed example). Read `state.yaml` in the task folder for what Kira knows: repositories, setup, pull requests, CI, delivery, operations, runs and late answers.

Actions of `state`. There is no action for branches: run git in Bash and Kira follows it. A worktree added in Bash, in the task's worktree folder, joins the task, and `worktree.prepare` makes one for you.

- `worktree.prepare`: give each repository of the task a worktree and run its prepare script. Args: `repo` (optional; without it, every repository of the task). The reply lists one item per repository, and `state.yaml` `repos[].prepare` shows `ready`, `none`, `running`, `failed` or `approval`. The script of someone else's branch runs only after you approve it.
- `operation.cancel`: stop one running git operation of the task, such as a slow fetch or push. Args: `opId` from `state.yaml`.
- `step.finish`: report how the step ended. Call it once, last. In a session only `done`. The reply lists the task's artifacts. Args: `status`, `reason`, `conflictedFiles`, `lastGitError`, `tried`.
- `finish_step`: the same report, for a smart script run. Arguments: `status`, `summary`, `reason`, `conflictedFiles`, `lastGitError`, `tried`.

### Orchestrator tools

Only a task of kind orchestrator carries these. A child task never does.

- `create_task`: ask the user to approve a child task. The call waits for the answer, up to 30 minutes. The result is `created` with the `taskId`, `denied`, `timeout` or `failed`. The child starts on the first step of its workflow with your brief as its first handover, and waits for the user to run it. Arguments: `title`, `workflow` (id or name), `repos` (0 to 10 items of `repo` and `base`), `brief`.
- Read your children in `state.yaml` (`chain`): step, finished, archived, newest handover.
