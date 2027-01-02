# Review P1022: opening and stream A

- Base: `fd8032ccdf`, merge-base with `origin/chapter/v0.4.10`.
- Tip: `8ffee11e06`, branch `stream/p1022-a`. 15 commits, 271 files, +22,888/-19,816.
- Scope: test strength, `kira-wire` split, `DoorKey.Read` and test key store, duplication.
- Method: source and raw diffs read. Wire types, constants, methods, channels of base and tip compared item by item with a
  throwaway script outside the tree. Owners through CodeGraph, `primitives.md`, `families.ts`. Nothing built, linted or
  tested. Scenarios come from reading, none was reproduced.
- Not read in full: line-by-line text of moved Go type copies (script compared them), licence and ledger changes.
- Count: 1 important, 5 minor.

## Important

### I1. `homecheck` `TestRefuses` passes with every refusal removed

`apps/kira-space/tools/homecheck/main_test.go:114`

Test runs `--backend never-run` and asserts only exit 2 plus empty stdout. `run` gives exactly that for any error,
including "the upgrade program does not start", and it starts that program before it prints anything. Before this branch the
default upgrade was built in, so a lost refusal went on to a successful check and the test failed.

Scenario: an edit to `refuse` (`main.go:69`) breaks the `os.SameFile` walk or the `app.lock` test. All five cases copy the
folder, fail to start `never-run`, return 2 with empty stdout. Test stays green. A user then checks the live home while
Kira Space writes to it, which the tool promises to refuse.

Fix: give each case its expected text and assert it on stderr: `errLive` for the three live cases, "a running Kira Space
holds this folder", "the folder has no kira.db".

## Minor

### M1. A new approval kind of the block no longer fails a test

`apps/kira-space-gpui/crates/kira-svc-approvals/src/block.rs:19`

Removed test `the_kinds_are_the_programs` compared `BLOCK_KINDS` with every `Approval*` constant of Go
`door/shared.go`. Values now come from generated `door::APPROVAL_*`, so a renamed or removed kind breaks the build. An
added one does not: nothing ties the list's completeness to the door.

Scenario: block gains `ApprovalTableEdit`. `APPROVAL_TABLE_EDIT` is generated, unused and public, so no warning. `owns`
drops the request with one log line. User never sees it, and the held call waits until it expires.

Fix: generator writes `APPROVAL_KINDS` with all of them, `BLOCK_KINDS` becomes that list. Otherwise restore the test
against the generated file.

### M2. Hand-kept core types can drift in two ways the recorded values do not show

`apps/kira-space-gpui/crates/kira-wire/tests/contract.rs:134`, `apps/kira-space-gpui/crates/kira-wire/src/core/`,
`apps/kira-space/internal/flowharness/wiretypes/`

Recorded values hold both sides to one JSON, and missing or stale rows fail on both. Two gaps remain now that one generator
no longer writes both sides:

- New field on one side only. `difference` takes an absent key as equal to a zero value. A Rust field with a serde default,
  or a Go `omitempty` field, passes with no new recording. `SCHEMA_HASH` covers the generated half only. Events are caught
  at run time, in flows that receive them, by strict `CheckEvent`.
- Constants. Nothing compares string sets, such as `EventKind` (`core/harness.rs:10`) with Go
  `wiretypes/harness/types.go:35`.

Scenario: a porting phase adds `retryAt` with a default to a core result and skips the Go copy. Both contract tests pass.
Flow test authors see no such field, and a wrong value goes unnoticed.

Fix: for plain rows, fail when an encoded key is absent from the recorded value, unless listed. Record constant sets once
in the same JSON and check both sides. If not worth it for copies that end with the ports, write the accepted gap in the
`primitives.md` row of the core types.

### M3. Arm R of the details benchmark runs with another prompt, silently

`apps/kira-space/tests/claude/details_spike_test.go:104`

Tool load hint (`LoadHint` for the state and create-task tools) was removed from arm R. A comment says it waits; no phase
is named and the run does not stop. Plan requires a held check to name its phase, and its "Decided after stream A" list
covers `compact_reminder_test.go` and `dbmcp_test.go` only.

Scenario: someone runs the opt-in benchmark. Arm R lacks the hint, spends extra turns finding tools, and its numbers are
compared with earlier ones as if the prompt were the same.

Fix: `t.Fatal` for arm R naming P1035 or P1041, as the plan does for the two others, and add this file to that list.

### M4. `TestHttpSendFailure_OpLogErrorNeverContainsSecret` no longer reads the op log

`apps/kira-space/internal/bridge/http_test.go:174`

Old test read the stored `op_log.error` column. New one checks the block's op-end error, the only source of that column:
Rust `kira-svc-oplog/src/block.rs:156` stores the same text, cut to length. Protection is equal today, but the name claims
storage and no test covers the stored half.

Scenario: Rust op log later fills `error` from another field that is not masked. This test stays green under a name that
says the log is checked.

Fix: rename to the op-end error. Add the stored half to an existing HTTP failure flow: secret absent, placeholder present.

### M5. A full recording keeps rows that no longer exist

`apps/kira-space/cmd/wirerecord/write_test.go`

Write no longer clears old files, since core rows cannot be recorded again from the block. A removed block method leaves its
row behind. Contract tests report it as stale, but recording again does not remove it.

Scenario: a block method is dropped, generator and recorder run, both contract tests stay red until the JSON is edited by
hand.

Fix: on a full write, delete rows the generated registry owns and no longer lists. Keep plain rows.

## Checked, clean

- **Wire split.** No type, field, JSON name, constant, method or channel lost or changed. Only differences: `DbAuditEvent`
  moved to generated `bridge`, still exported as `adewire::DbAuditEvent`; `KeyRead.userConfirmed` and door constants added;
  schema hash. `METHODS` join fails the build on a repeat.
- **Key over sealed values.** `cmd/kira-data/key.go:35`: create needs `mayCreate`, and either no sealed value in `data.db`
  or `userConfirmed`. No other door path creates. `ReadKey` adds only when a read found no item; a duplicate is read again,
  never updated. Malformed, refused and locked items stay untouched, confirmed or not. No Rust caller sets
  `userConfirmed` yet, so who may set it is for the review of that caller.
- **Old delete path.** `loadOrCreateKeyIn` (`internal/secrets/keyring_darwin.go:97`) still deletes a malformed item and
  creates a new one. Only the Go core reaches it, through `secrets.New`. It predates this branch. D3 must remove it, as
  planned.
- **Test key store.** Development key sits behind the `kiratest` tag; `kiratest` with `production` does not compile.
  `normalbuild_test.go` builds untagged `kira-data` and calls a real test-build method, so it is not vacuous.
- **Tests against copies.** `TestParity` still reads the real `appwire.Wired`. `channels_test.go` holds `BlockChannels` to
  the door both ways. `go_copy.rs` compares SQL with the Go originals until D3. Upgrade tests read the product store's own
  `.sql` files. `runnerpeer` constants equal the daemon's. `connfiles` upgrade test runs the real step's updates and fails if
  it does not find both.
- **Duplication.** `runnerpeer`, test-owned run file renderer and second `gitwire` output copy Go code that D3 or later
  ports delete; each is small or generated, and planned. `kiraSteps` goes through `sqlitex.LoadMigrations`.
  `primitives.md` rows follow the moved owners. No new guard needed.
