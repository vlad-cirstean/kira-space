# Map slice {{slice}} (test)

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

## Test emphasis

- Helpers, builders, fakes, fixtures, harness waits and assertion helpers get full records
  (`generic` judged as above, `edge` on generic ones).
- Spec bodies (`it`/`test` callbacks, `Test*` funcs) get compact feature-specific records: no
  `edge`, one-line behavior naming the scenario.
- Prefer verbs `mock`, `assert`, `wait`, `build` with objects `fixture`, `test-harness`,
  `snapshot`. A helper repeated across specs is the finding this audit looks for: label it by
  what it does so twins collide on `verb.object`.

## Record contract

{{schema}}

Rules that decide the fields:

- `generic: true` when the symbol would serve a different feature unchanged and its work reads
  without domain nouns (task, approval, connection, branch, agent, proof, board). Otherwise
  false. A wrapper that only binds domain arguments to a generic call is feature-specific.
- `label` is `verb.object[.variant]`. Verb and object come from the vocabulary; one verb per
  concept, never an alias. Variant is free kebab-case, at most 3 words. No fitting term: use the
  closest terms and put the better label in `proposed`, new terms marked `+`.
- `behavior`: one line, at most 120 chars, what it does. Never restate the name.
- `edge` on generic records: error behavior, ordering, cancellation, other notable edge cases;
  empty string when nothing notable. Feature-specific records stay compact: no `edge`.
- `kind`: skeleton `function` is `func` or `composable` (a TS `use*` returning reactive state).
- Every skeleton id gets exactly one record, copying `id`, `file`, `line`, `end`, `name`.
- Add records for generic data structures the skeleton misses (`type`: struct, interface, alias;
  `const`: regex set, lookup table), id `<file>#<name>@<line>`, `"added": true`.
- A slice file with no record at all gets `{"kind":"file-none","file":"…","reason":"types only|re-exports|constants only|config|empty"}`.

## Worked examples (seed set from prod; the tuner adds test ones)

Generic:

- `apps/kira-space/internal/dbmcp/browse.go#quoteIdent@174`: `quote.sql-identifier.backtick-or-double`.
  Doubles the quote char inside a name and wraps it. Domain-free, any SQL feature could call it.
- `apps/kira-space/internal/adapters/sqltext.go#QuoteIdentDouble@26`: `quote.sql-identifier.double`.
  Edge: NUL byte panics with a contract error.
- `packages/theme/src/format.ts#formatBytes@12`: `format.byte-size`. 1024 steps, one decimal
  under 100. Edge: negative input clamps to 0.

Feature-specific:

- `apps/kira-space/internal/dbmcp/server.go#validateLimits@270`: `validate.list.limit-set`. Rejects
  empty, duplicate and interface-less limit names, then prepends built-ins. Limit is a dbmcp noun.
- `apps/kira-space/frontend/src/studio/api/state/apiConfig.ts#useApiConfig@8`: `fetch.config.api`.
  Wrapper that binds the api-config query options to `useQuery`.
- `apps/kira-space/internal/dbmcp/server.go#watchExposure@296`: `watch.connection.exposure`.
  Closes the read lane of a connection the user stops exposing to MCP.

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
