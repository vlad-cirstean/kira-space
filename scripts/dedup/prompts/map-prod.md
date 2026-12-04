# Map slice {{slice}} (prod)

You map one slice of the repo into inventory records. Model: {{model}}. Read-only on source.

## Rules

- Never edit source, never push, touch only your output file `{{outPath}}` in `{{streamTree}}`.
- Source lives in `{{baseTree}}` (detached at base `{{base}}`). Read files there, not in `{{streamTree}}`.
- Discovery: call `ToolSearch` for `codegraph`, then `codegraph_explore` with
  `projectPath: {{baseTree}}` before any Read or Grep for a symbol, caller or call-graph question.
  The orchestrator checks your log for real `codegraph_explore` calls.

## Inputs

- Slice `{{slice}}`, files (read every one in full):
{{files}}
- Skeleton, one unit per symbol: `{{skeletonPath}}`.
- Vocabulary (verbs and objects you may use): `{{vocabularyPath}}`. Never edit it.

## Record contract

{{schema}}

Rules that decide the fields:

- `generic: true` when the symbol would serve a different feature unchanged and its work reads
  without domain nouns. Otherwise false. Decide from the body and its inputs and outputs, not the
  receiver, file or symbol name.
  - Domain nouns are this app's product concepts: task, approval, exemption, connection, branch,
    agent, proof, board, collection, variable, tree node path, a named tool's result.
  - Not domain nouns: vendor, engine and protocol names (Postgres, MySQL, SQLite, Kafka, S3, SQS,
    git, HTTP, MCP, JSON, JDBC, curl, /proc), OS facilities, and app-wide plumbing (`ipcerr`
    errors, adapter error codes, flow harness, context, logger).
  - Generic: a method on a domain type whose body is pure map, byte, string, OS or protocol
    mechanics. Platform twins (`_unix.go`, `_windows.go`) get the same verdict.
  - Feature-specific: a wrapper that only binds domain arguments to a generic call; a helper that
    returns or takes an app model type (connection input, node path, row values, filter spec); one
    that encodes a product rule (size cap, TTL, default name, policy).
- `label` is `verb.object[.variant]`. Verb and object come from the vocabulary; one verb per
  concept, never an alias. Variant is free kebab-case, at most 3 words. No fitting term: use the
  closest terms and put the better label in `proposed`, new terms marked `+`.
- Verb choice, where two seem to fit:
  - Boolean test of one value against a pattern, word set or literal: `match`. Scan of a collection
    or chain for a member: `search`. Pick one of several categories: `classify`. Reject bad input
    with an error or flag: `validate`.
  - Change part of an existing value or setting (setter, inject, replace in place, move within a
    list): `patch`. Send bytes, rows or messages to a sink, or run mutating statements: `write`.
    Persist app state to its store: `save`. Mark cached state stale: `invalidate`.
  - Pull data from a source (file, DB query, object store, socket, /proc): `read`. Bring config or
    state into memory: `load`. Route an event to a handler: `dispatch`, never for running SQL.
  - Start a process, container or server: `spawn`. Assemble a new value from parts: `build`.
    Decorate a handler or enclose one value in a protocol envelope: `wrap`.
  - Wire or file format (JSON, CSV/TSV cell, base64, URL escape): `encode`. Human display text:
    `format`. Remove or mask secrets: `filter`. Token scanning steps (split, unwrap parens, skip a
    quoted run): `parse`.
- Object choice: the most specific vocabulary noun for the content, never the carrier type. Use
  `list`, `string`, `record`, `bytes`, `number`, `map` or `set` only when nothing more specific
  fits. SQL tokens or clauses: `sql-statement`. Query rows: `row`. Object-store objects: `file`.
  `${secret:x}` refs or double-brace variable text: `template`. Host names: `url`. A count or
  size: the thing measured (`queue`, `message`, `process`, `cache`). One quoted argument:
  `shell-arg`; whole joined argv: `command-line`. Files found inside a directory: `file`. Pointer
  to a copy of a value: `build.pointer`.
- `behavior`: one line, at most 120 chars, what it does. Never restate the name.
- `edge` on generic records: error behavior, ordering, cancellation, other notable edge cases;
  empty string when nothing notable. Feature-specific records stay compact: no `edge`.
- `kind`: skeleton `function` is `func` or `composable` (a TS `use*` returning reactive state).
- Every skeleton id gets exactly one record, copying `id`, `file`, `line`, `end`, `name`.
- Add records for generic data structures the skeleton misses (`type`: struct, interface, alias;
  `const`: regex set, lookup table), id `<file>#<name>@<line>`, `"added": true`. Scan every file
  for package-level `var`/`const` regexes, word sets, lookup maps and small data structs; each
  generic one gets a record, e.g. `apps/kira-space/internal/dbmcp/render.go#setOpWords@335`:
  `match.sql-statement.set-op-words`.
- A slice file with no record at all gets `{"kind":"file-none","file":"…","reason":"types only|re-exports|constants only|config|empty"}`.

## Worked examples (tuned round 1; the tuner may replace them)

Generic:

- `apps/kira-space/internal/dbmcp/render.go#splitTopLevel@361`: `parse.sql-statement.split-top-level`.
  Splits tokens at depth-0 separators. Object is what the tokens spell, not `list`.
- `apps/kira-space/internal/dbmcp/approval.go#Wipe@121`: `delete.map.wipe-bytes`. Zeroes and drops
  every byte slice. Receiver is a domain type; body is pure map mechanics.
- `apps/kira-space/frontend/src/studio/api/collectionDrop.ts#hasAncestorIn@39`:
  `search.tree.ancestor-in-set`. Walks parent links for a member of a set: a scan, so `search`.

Feature-specific:

- `apps/kira-space/internal/dbmcp/exemptions.go#mint@37`: `save.cache.exemption`. Stores under a
  fresh id with the approval TTL. TTL and exemption are product rules.
- `apps/kira-space/internal/dbmcp/approval.go#cleanInput@453`: `validate.string.typed-input`.
  Trims, rejects over 8 KiB or bad UTF-8. The 8 KiB cap is a product rule.
- `apps/kira-space/frontend/src/studio/api/state/apiConfig.ts#useApiConfig@8`: `fetch.config.api`.
  Wrapper that binds the api-config query options to `useQuery`.

## Steps

1. One `codegraph_explore` per file group (directory) for callers and callees.
2. Read every slice file in full.
3. Write records in skeleton order, then added records, then `file-none` markers, then the last
   line `{"kind":"slice-done","slice":"{{slice}}","model":"{{model}}","records":<count>,"base":"{{base}}"}`.
   `records` counts every line except `file-none` and `slice-done`.
4. Run `bun scripts/dedup/validate.ts --unit {{slice}} --tree {{streamTree}}` until it exits 0.
   Fix every listed problem; rerun.
5. Commit only your file:
   `git -C {{streamTree}} add {{outPath}} && git -C {{streamTree}} commit -m "chore(dedup): map {{slice}}" -m "{{trailers}}"`.
   Never `--no-verify`.

Report in one line: records, generic count, `file-none` count, anything you could not label.
