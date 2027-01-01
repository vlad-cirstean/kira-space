# Review 3, wave 3, session 1: P1018, P1019 and P1020

Base `9bf35104b2` (last commit of the review 2 fixes named in the task), tip `027308e46a`. Later review 2 fixes up to
`9efefa931a` are in the range and were read where they touch this area. Area: P1018 (storage, settings, log of
operations, tabs, secrets, doors, assembly), P1019 (processes, base, log, messages), P1020 (files, config files), with
their fix commits. Runner protocol and journal belong to session 2's review.

Findings come from reading source against the Go code, with these probes, all removed again: SQLite's vacuum pragma in
Python, one process deadline test, one of `redact_json`, 208 YAML texts and 6,174 edits through both the Go and the
Rust code. No suite, build or lint was run to confirm green.

Count: 2 important, 11 minor. Crates are in `apps/kira-space-gpui/crates/`.

## Important

### 1. Start gives back one page of a large database, not all

`kira-svc-store/src/maintenance.rs:22` (`reclaim`) runs `PRAGMA incremental_vacuum` through `execute_batch`. SQLite
frees one page per step of that statement. `rusqlite` 0.44 steps a statement of a batch once. Go's `Exec` steps to the
end. Probe on a database with 2,005 free pages: 2,004 left after one step, 0 after all steps.

Failure: a user deletes history and `kira.db` holds 200 MB of free pages. Each start frees 4 KB and logs "reclaimed
freed pages" with the full 200 MB. The file never shrinks. No test covers it.

Direction: prepare the statement and step until no row is left. Test by free pages after the call.

### 2. JSON that `serde_json` refuses is logged with its secrets

`kira-svc-oplog/src/redact.rs:81` (`redact_json`). Each nested value is decoded by `serde_json`. When one fails, the
whole text goes to `redact_text`, which masks URL credentials only. Keys such as `password` are then not looked at.
Go's decoder accepts a lone surrogate escape and bad UTF-8, puts U+FFFD there and still masks by key.

Failure: `{"password":"hunter2","note":"\ud83d"}` (a string JavaScript cut in the middle of an emoji) is kept as it
is, in the operations panel and in `op_log`. A byte that is not UTF-8 does the same. A seeded test shows both. The
function has no caller yet, so nothing leaks today. Its first caller would.

Direction: a text that cannot be decoded must not be kept. Replace a bad string alone, or the whole text by a marker.
Add the case to `json_hides_secrets_and_keeps_numbers`.

## Minor

### 3. A tab whose state holds half an emoji is lost

`kira-svc-tabs/src/tabs.rs:53` (`list`) parses `state_json` with `serde_json` and drops the row on an error. Go checks
with `json.Valid`, which accepts `"\ud83d"`. Failure: the old app stored a console text cut inside an emoji. After the
upgrade that tab is gone, and the next save prunes its row with the text. Same root as finding 2. Direction: read such
escapes as U+FFFD in one shared place, or keep the row.

### 4. A call that ends after the settings write leaves the Go program on old rules

`kira-svc-settings/src/service.rs:236` and `:247`. After the commit, `judge` and `block.changed` use the caller's
`ctx`. If the caller is cancelled in that moment, the door call fails, one warning is logged, and the next write
compares with the new state. The Go program is never told. Failure: owner tightens the exec rules, the call is dropped
after the commit, database agents go on under the old rules until the next start or the next change. Rare: the app's
write queue drops no call before quit. Direction: after the commit run on the service's own `ctx`.

### 5. Backup names app version 0.0.0

`kira-assembly/src/lib.rs:61` passes `env!("CARGO_PKG_VERSION")`. Every crate is `0.0.0`. The real version is
`KIRA_APP_VERSION` (`kira-app/src/desktop.rs:30`). Failure: a user who restores by hand reads `backup.json` to find
the version to install, and it says `0.0.0`. Direction: the caller of the assembly passes the version.

### 6. A broken `review.db` copies both databases at each start, and can stop the app

`kira-svc-store/src/home.rs:144`. A review step that fails each time leaves the versions as they were. `keep_open`
then answers false, so each start copies `kira.db` and `review.db` again. An error while copying `review.db` ends in
`OpenError::Backup` and the app does not start. The plan says a failure of `review.db` lets the app start. Failure:
`review.db` is damaged, a review step is pending, `kira.db` is newest: no start at all. Direction: when only
`review.db` is pending, an error of its copy disables reviews and goes on. Keep an open copy whose versions are equal
to the current ones.

### 7. An unreadable `backups/open` is never replaced

`kira-svc-store/src/backup.rs:82`. An unreadable manifest gives `Ok(true)`: the copy counts as good. `close` then
fails at each start, so the folder stays. Failure: `backup.json` is cut by a power loss. The next upgrade sees `open`,
makes no copy and runs its steps. Its databases have no backup, against the rule "never continue without a backup".
Direction: move the folder aside under a name of its own and copy again when a step is pending.

### 8. A locked database makes the start hang with no message

`kira-svc-store/src/backup.rs:154`. `run_to_completion` sleeps 5 ms and tries again on busy and locked, with no end.
Failure: another tool holds an exclusive lock on `review.db` during an upgrade. The app shows no window and logs
nothing. Direction: step by hand with a deadline, then the error a held database already has.

### 9. Operations of the Go program stay "running" after it dies

`kira-svc-oplog/src/block.rs:66`. Operations the Go program started are ended only by its own notices. Nothing settles
them when its process is lost and started again. Failure: the program crashes in a query. The panel shows the query as
running until the app quits. No plan names who does this. Direction: name it in P1022's plan: settle them as failed
when the connection ends.

### 10. Some edits of a hand-written config file are refused where Go makes them

`kira-config/src/yaml/edit.rs:305` (`lines_at`) and `:393` (`replace`). The edit answers "this file's layout cannot
take that edit" in these cases, the text stays whole:

- No line break at the end of the file, and the new value is text that ends with one: `a: 1` and `b` set to
  `"l1\nl2\n"`. The final break is cut off, so the value differs.
- A space after the old value, `a: 1 `, and a new value of several lines. The space stays behind the block text.
- A file that ends in a block text without a line break, `a: |` and `x`: every new key is refused, `b: 7` too.
- A comment indented less than usual below the last entry, a byte order mark, or the same key twice.

Failure: owner writes a script file by hand in an editor that adds no final line break. Saving its multi-line command
in the form fails with a YAML syntax message. 158 of 6,174 probes differ this way. None wrote a wrong value. First
user is P1035. Direction: write the final break when the value needs it, and cut blanks up to the line's end with the
old value.

### 11. Helpers of `kira-files` without a named caller

P1020's table "Code without a caller" does not name `temp_file`, `temp_dir`, `set_times`, `lstat`, `mkdir` and
`valid_name`. The plan lists them only as methods to port. Direction: name the first caller of each, or remove it.

### 12. Parts of P1018 without a named caller

P1018's table does not name `SettingsService::watch`, `push_inbound` and `forget_window` of `kira-svc-tabs`, nor
`redact_argv` and `redact_json`. Direction: name the phase of each. P1027 (windows) and P1028 (git) fit.

### 13. The same lock helper written many times

`mutex.lock().unwrap_or_else(PoisonError::into_inner)` has its own free function in `kira-svc-oplog/src/log.rs:61`,
`kira-svc-oplog/src/service.rs:44`, `kira-config/src/folder.rs:78`, `kira-runner-journal/src/lib.rs:26` and
`kira-backend/src/server.rs:74`, and stands inline in about 25 more places. `primitives.md` has no row and
`families.ts` no family. Wave 4 adds more. Direction: one function in `kira-base`, a row, and a family on
`PoisonError::into_inner`.

## Duties of P1021

- **Unused port code.** P1019's table names a caller for each module. P1018 and P1020 have the gaps of findings 11 and
  12. The other unused items have a caller phase. `LastValid` comes with `Folder`, P1035.
- **Test ledger.** Complete for P1018, P1019 and P1020: each row is `ported`, `drop` or `keep`, none is open. Each
  Rust test named exists in its crate. Each Go test of the packages checked (`configfs`, `fileservice`, `fswatch`,
  `bytelru`, `procgroup`, `toolexec`, `loginshell`, `cliprobe`, `localsock`, `logging`, `linewriter`, `secrets`,
  `storage`, `oplog`) has a row. Checked by script over the files. `bun run tests:ledger` itself does not run here: it
  needs the built phone app.
- **Guard `gpui-settings-write`.** The widening is fine. Only `kira-svc-settings/src/service.rs` names the constant
  besides the owner. `lint:crates` keeps `kira-svc-*` from reaching any screen crate, so screen code cannot hide
  there. A narrower pattern, `kira-svc-settings/` alone, would do as well and still catch a second registration. Not
  needed.

## Checked, nothing found

- Schema steps, open settings, home lock, kill points between steps, order of copy and rename.
- Cipher envelope, scopes, key answers, no key in logs or `Debug`.
- Settings values and messages, layout, tab save and move, doors, service start and stop.
- `run` with deadline, token and dropped future; lookup of tools; login shell; probe cache; local socket.
- Rooted file access with links and swaps, atomic write, lock, watch scope, overflow, debounce.
- YAML reading: types, values and places equal to Go's. Differences are harmless: Rust accepts a few texts Go refuses,
  and refuses nesting over 255 levels. Schema, references, `AGENTS.md` and folder rules equal.

Not checked: macOS keychain and FSEvents at run time, and the tests of this area as a whole.
