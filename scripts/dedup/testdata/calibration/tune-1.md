# Vocabulary tune, round 1

Input: `disagreements-1.json` (80 of the round-1 sample), `round-1.json`, full `sonnet/` and `opus/`
calibration files (all 2,224 pairs, not only the sample). Ids below drop the `apps/kira-space/`
prefix.

## Where R and L were lost

- R (generic recall) has two parts. Opus-generic records Sonnet left out entirely (added records):
  test 8, go 6, frontend 3 of 95, 107, 30. Sonnet added 5 records in all, Opus 21. Opus-generic
  records Sonnet marked feature-specific: test 14, go 16, frontend 4.
- L (verb.object): object drift outweighs verb drift. Sonnet names the carrier type (`list`,
  `string`, `number`, `record`, `result-set`) where Opus names the content (`sql-statement`, `row`,
  `message`, `file`). Verb drift clusters on predicates (`classify`/`match`/`search`), setters
  (`write`/`save`/`patch`/`merge`), redaction (`escape`/`filter`), running SQL
  (`load`/`dispatch` vs `read`/`write`), and `build`/`wrap`.

## Changes

- Vocabulary version 1 to 2.
- Accepted verb `invalidate`: 7 proposals in S015 and S058, both models
  (`internal/dbmcp/server.go#MarkStale@105`, `internal/enginecache/generation.go#bumpTarget@33`,
  `frontend/src/studio/api/state/apiQueries.ts#refreshApiQuery@159`). Mark-stale is neither
  `delete` nor `cache`.
- Accepted object `pointer`: 3 proposals in T010 and T012
  (`internal/flows/dbflow/helpers_test.go#ptr@23`, `grid_clipboard_test.go#sp@21`,
  `internal/flows/gitflow/ops_local_test.go#ptr@144`). Opus chose `build`, Sonnet `wrap`; prompts
  now name `build.pointer`.
- Not accepted (one slice only): `+redact` (S056), `+reveal` and `+move` (S015), `+mcp-tool` (S057).
- Aliases `redact`, `mask` to `filter`: `internal/datagrip/jdbc.go#redactURLCredentials@219`,
  `#redactUserinfo@223`, `#redactQueryCredentials@247` (Sonnet `escape`, Opus `filter`).
- Aliases `update`, `set`, `inject` to `patch`: `internal/enginecache/lru.go#Update@98`,
  `#SetBudget@58`, `internal/connections/uri.go#injectURIPassword@85`, `#foldPassword@32`.
- Alias `count` to `measure`, `start` to `spawn`, `send` to `write`:
  `internal/flows/dbflow/postgres_test.go#startPostgres@20` (`build` vs `spawn`),
  `sqs_test.go#send@54`, `#depth@64`.
- Generic definition sharpened in both map prompts: decide from body and inputs/outputs, not
  receiver or file; list of domain nouns versus non-domain vendor, protocol and plumbing names;
  platform twins share a verdict; app model types and product rules make a record
  feature-specific. Evidence, Sonnet said feature-specific, Opus generic:
  `internal/dbmcp/approval.go#Take@114`, `#Wipe@121` (domain receiver, map body);
  `internal/editorlaunch/start_unix.go#detach@13`, `start_windows.go#childEnv@15` (OS glue);
  `internal/flows/dockerflow/edit_test.go#ipcCode@114`, `gitflow/bound_test.go#boundCode@18`
  (`ipcerr` plumbing); `dbflow/sqs_test.go#send@54` (vendor);
  `frontend/src/studio/api/SecretCellInput.vue#commit@17`, `#cancel@23` (settle-once mechanics).
  Sonnet generic, Opus feature-specific: `dbflow/kafka_browse_test.go#kafkaTopic@24`,
  `second_client_test.go#tableNodePath@143`, `#inputFromConfig@192`, `#vals@173`,
  `dbmcpflow/browse_test.go#idFilter@118`, `#decodeCount@106` (app model types),
  `internal/dbmcp/exemptions.go#mint@37`, `#claim@62` (TTL rule), `internal/dbmcp/approval.go#cleanInput@453`
  (8 KiB cap), `gitflow/main_test.go#TestMain@10`, `dockerflow/main_test.go#TestMain@10`.
- Verb rules: predicate `match` vs scan `search` vs `classify` vs `validate`
  (`internal/enginecache/pages.go#isSpace@100`, `internal/dbmcp/render.go#tokIsWord@481`,
  `#setOpMovesColumn@339`, `gitflow/ops_local_test.go#contains@18`,
  `frontend/src/studio/api/collectionDrop.ts#hasAncestorIn@39`); `read.row`/`write.sql-statement`
  for second-client SQL (`dbflow/second_client_test.go#sqliteRows@22`, `#pgRows@83`,
  `#sqliteExec@68`, `#pgExec@119`); `wrap` vs `build` (`internal/dbmcp/render.go#textResult@72`,
  `#errResult@77`); `encode` vs `format` (`dbflow/grid_clipboard_test.go#tsvCell@26`,
  `#jsonString@50`); token steps are `parse` (`render.go#splitTopLevel@361`, `#unwrapParens@378`,
  `#parenGroups@389`).
- Object rule: content noun over carrier type. Evidence: 8 go `list` vs `sql-statement`
  (`render.go#splitTopLevel@361` and token helpers), 5 test `result-set` vs `row`
  (`second_client_test.go#scanRows@32`), `number`/`set` vs `message`
  (`kafka_produce_test.go#kafkaEnd@47`, `kafka_browse_test.go#kafkaGroupNames@50`), `record`/`string`
  vs `file` (`s3_object_test.go#s3Put@22`, `#s3Body@35`), `secret` vs `template`
  (`internal/connfiles/file.go#SecretName@336`, `#RefOf@344`), `command-line` vs `shell-arg`
  (`internal/dbmcp/exec_tools.go#argvText@662`, `dbmcpflow/e2e_exec_util_test.go#hdr@33`).
- Added-record rule made explicit (scan package-level regexes, word sets, lookup maps, small
  structs) with a real example. Evidence, Opus-only added generics: `internal/dbmcp/render.go#setOpWords@335`,
  `#endsProjection@505`, `#castTypeNames@627`, `#sqlToken@511`, `internal/enginecache/lru.go#LruEntry@27`,
  `dbflow/grid_clipboard_test.go#tsvNeedsQuote@23`, `#csvFormula@24`,
  `gitflow/detail_test.go#hunkRe@51`, `frontend/src/studio/api/VariablesMatrix.vue#ARROW@276`.
- Test emphasis: polling helper is `wait`, not `assert` (`dbmcpflow/exec_stop_test.go#assertGone@163`);
  fakes are `mock.<what it fakes>` (`dbflow/s3_object_test.go#aclDenyingProxy@118`,
  `gitflow/credential_test.go#smartHTTP@21`); `Test*` never generic.
- Worked examples replaced: prod 3+3 and test 3+3, each picked from a top disagreement pattern.
- `validate.spec.ts:71` used a literal `vocab: 2` as the out-of-range version; it now uses
  `vocab.version + 1`, so the mandated per-round bump keeps the suite green. Outside the tuner's
  file list; flagged for the orchestrator.

## Expected effect

- R: matching the added records alone lifts test to about .85, go to about .85, frontend to .87
  (both/og with the 17 unmatched Opus generics paired). The generic rules target the other 34
  one-sided verdicts.
- L: object rule plus verb rules address most of the about 72 go, frontend and test verb.object
  splits by pattern count. Both models rerun on the new prompts, so the gain depends on Opus
  following the same rules.

## Model-capacity issues (input to Sonnet vs Opus)

No prompt edit fixes these:

- Opus disagrees with itself across similar symbols: `classify.string` for
  `internal/connections/resolve.go#isLoopback@154` but `match` for every other predicate; `write`
  for `lru.go#SetBudget@58` but `patch` for `#Update@98`; `format.json` for
  `grid_clipboard_test.go#jsonString@50` but `encode` for `e2e_helpers_test.go#leakForms@136`. Part
  of L is reference noise, not Sonnet error.
- Verdicts that need cross-file reading of callee types: `kafka_browse_test.go#readAll@72` (pages
  through an app `DataStream`), `console_mysql_test.go#errnoOf@88` (harness error JSON),
  `browse.go#UnmarshalJSON@37` (filter scalar). Sonnet judges by body shape; Opus follows the
  types. Rules help only where Sonnet reads the callee.
- Added records: Sonnet skips optional work (5 vs 21 added). An explicit rule may raise it, but
  completeness under a long slice is a capacity trait; watch the round-2 count.
- Borderline product-rule calls (`helpers_test.go#gitNow@162`, `#newSQLiteFile@26`,
  `loader.go#problemSig@132`) where either verdict is defensible; expect residual K noise.
