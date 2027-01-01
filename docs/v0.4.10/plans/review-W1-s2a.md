# Review 1, wave 1, session 2: P1004 and P1005

Base `59bf798946` (merge-base with `origin/main`), tip `5c64d52c44`. Area: P1004 (two doors) and P1005 (old data
files, upgrade list, test ledger). P1006 is not covered.

Findings 1 and 2 were shown by one throwaway test in `oldhome`, since removed. The rest come from reading source.
Paths under `internal/` and `tools/` are in `apps/kira-space/`.

## Important

### 1. Upgrade compare accepts an upgrade that stops early or never runs

`internal/flowharness/oldhome/compare.go:79` (`Upgraded`) and `started` both call `Expect(old, after.Versions)`. The
target is the version the backend reached, so later steps are never expected. Seed: old and new home both at 140 gives
no difference and no changed rule, in `Upgraded` and `Compare`.

Callers do not close the gap. `TestUpgradeKeepsEveryRow` and `TestUpgradeFromEachStep` never assert the newest version.
`TestUpgradeKilled` reads `last` from the result, so it notices only when no step runs. `reviews_test.go:52` asserts only
that `review.db` grew.

Failure: P1018 Rust store stops at step 153 of 155. Steps 154 and 155 never ran, yet these tests pass and `home:check`
reports a good home.

Direction: require each opened file to be at the newest version in `SQLSteps`, with `review.db` not opened as the
only named exception.

### 2. Upgrade compare hides rewritten user text

`internal/flowharness/oldhome/read.go:208` (`text`, `canonicalJSON`). Every text value starting with `{` or `[`, in any
column, is parsed and written again before compare. Key order, whitespace and duplicate keys are lost. Seed:
`{ "b":1, "a":2, "a":3 }` equals `{"a":3,"b":1}`. NULL also equals text `NULL`, and integer 7 equals text `7`.

Failure: a Rust step or start moves rows through a parsed JSON value. A user's JSON request body, saved MongoDB query or
recorded response is reformatted or loses a duplicate key. Upgrade tests and `home:check` report no change. P1005 plan
says no difference is dropped silently.

Direction: canonicalise only named columns a step rewrites; keep type in the compared value.

### 3. Boundary guard misses core repositories and models used by block code

`internal/block_test.go:30-35`: `Allowed` returns true for every mixed folder except `bridge`, so `storage/repos` and
`storage/model` pass whole. Block files use core `*repos.SettingsRepo` at `internal/bridge/dbmcp_api.go:13`, `:25`, `:38`
and `internal/bridge/keptvars.go:25`, `:44`. `testdata/block-known.txt` has no line for that use, and none at all for
`dbmcp_api.go`. `core:map` lists only uses inside one folder, so it misses them too.

Failure: P1015 empties the known list and the guard is green, while block code still reads core settings directly and
not through the door's `Settings.Get`. New uses of any core repository pass as well. P1022 finds them when it deletes the
files, the phase meant to have no open boundary work.

Direction: for mixed folders, resolve the used declaration to its file and report core ones.

## Minor

### 4. Ledger refuses valid open rows after P1022 in mixed folders

`tools/coremap/ledger.go:146`, in `checkLedger`: an open `port` row whose test
is gone passes only when its folder has no Go file. `bridge` and `storage/repos` keep block Go files after P1022. 13 open
`port` rows there belong to later phases:

- `bridge`: `TestWindowLaunches_*` (3, P1047), `TestDialogFilterTranslation` (P1032),
  `TestPatchTouchesRestrictedField_CoversEveryPatchField` (P1038), `TestGitHostService_OpenChangeRequestURL` (P1031),
  `TestLinkService_OpenExternal` (P1027), `TestMobileSupervisor` (P1054)
- `storage/repos`: `TestAdeLogsAppendTrim` (P1045), `TestApplyFolderHiddenSkipsChangedRepos` and
  `TestCodeReposRepo_Reorder` (P1032), `TestGitHostChangeRequestsRepo_PruneIdleKeepsActiveBackfill` (P1031),
  `TestRunnerSessionsSeqNeverMovesBack` (P1034)

Failure: P1022 deletes these tests and the ledger check fails with "no such test". Deleting the rows or marking a false
`drop` makes it green and loses the port duty. It fails loudly, hence minor.

### 5. `TestUpgradeRefused` never tests the Rust backend

`internal/flows/upgradeflow/refused_test.go:16` opens Go `storage.OpenAt`, whatever `KIRA_TEST_BACKEND` says. Its comment
waits for a harness feature that is already in the tip: `wireapp.NewRefused` (`73ec58127f`).

Failure: a Rust store that opens version 999 or 139 and writes to it passes this test.

### 6. `keep` rows are not checked against the helper list

`tools/coremap/ledger.go:164`, `checkWord`: `keep` needs only a reason. P1005 plan requires the package on the P1004 helper
list once that exists, and it exists (`areas.Helpers`). `SPEC.md` result admits the gap; nothing tracks it.

Failure: a package marked `keep` but not on the list is deleted in P1022 with its test, and no row ever asked for a port.

### 7. `ported` accepts a Rust test that never runs

`tools/coremap/ledger.go:254`, `rustTestFinder`: the pattern matches any attribute containing `test`, by function name
anywhere in the crate. `#[test] #[ignore]` passes, and so does a helper function under `#[cfg(test)]`.

Failure: a row closes on an ignored test or a helper of the same name, and P1022 deletes the Go test that did the work.

## No finding

- Door message types against their source types, secret hiding in logs, generated Rust types, and refusal of `Door` names
  on app services.
- `oldhome/steps.go` against SQL steps 141 to 155 and review step 9.
- `homecheck` refusal of live and held homes, private copy.
- Performance and duplication: nothing real.
