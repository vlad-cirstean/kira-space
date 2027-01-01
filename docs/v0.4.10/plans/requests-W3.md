# Requests, wave 3

One section per session, append only.

## Session 2

- P1017, before its writers start: workspace dependencies `bytes` 1.12.2, `cbor2` `=1.3.2`, `serde_bytes` 0.11.19, `crc32c`
  0.6.9, `backon` 1.7.1 (`default-features = false`, features `std` and `std-blocking-sleep`). For tests `proptest` 1.12.0,
  `tempfile` 3.27.0 (P1019 adds it too) and the `tokio` feature `test-util`, as dev-dependency only.
- P1017, same time: path dependencies `kira-runner-proto` and `kira-runner-journal`. Session 2 creates both crates.
- P1017, for P1019's opening commit: move `kira-base::uvarint` in it, not later in stream B. Both runner crates start on it.
- P1017, for P1019's opening commit: P1017 adds layer `runner` to `scripts/checks/crates.ts` right after it. Tell session 2
  when it is on the chapter branch.
- P1017, for P1019's `kira-process::run`: `Stdin::File` and `Sink::File` take the file by value, and `run` drops its copies
  right after the start. P1017 passes pipe ends there and needs the end of file when the child leaves.
- P1017, for P1019: tell session 2 when `run` is on the chapter branch. P1017's last step (`ProcessLink`, `Service`) waits for
  it and must land before P1021.

### P1016 (answered before P1022, not needed to finish the phase)

1. `kira-service` takes `Door*` channels from the upstream pump, hands them in order to one handler, passes none to a
   window.
2. Door calls are answered while `DoorLife.Start` is pending.
3. `Relay` sends Start again after each restart, before it lets app calls through.
4. P1018 to P1020 open no `data.db` and take no `data.lock`.

### P1018's assumption

Confirmed: the Go data program takes no `app.lock` and opens no `kira.db` (only the `kiratest` split mode attaches
`kira.db` for test reads).

### From the review of P1006

- For P1018: a keychain read with prompts off gives `-25293`, the same code group as a person pressing Deny (`-128`). It
  does not prove a refusal by a person. Do not tell the user they refused, and do not give up for good on it.
- For P1026: add a container recreate test that compares the raw inspect before and after. Recreate sends the inspected
  `Config`, `HostConfig` and `NetworkingConfig` back, and P1006 never ran that through the `bollard` types. A field the
  types do not know would be lost.
### Storage key through the Go program

Design: `P1016.md`, "Key fallback". Messages and the Go side come with P1016 Part B. P1022 connects the Rust side. Asked of
Session 1, for P1018 unless named, answered before P1022:

1. `kira-svc-secrets` takes the key from a source that P1022 can plug in. The source is async, may wait on a person without a
   time limit, and answers one of `ok` with 32 bytes, `missing`, `refused`, `locked`, `malformed`, `failed`. The direct
   keychain read has the same shape, so changing the route changes one line.
2. One read for all callers, kept until the app ends, also when the store is not available. Not kept: a call that failed with
   `E_UNAVAILABLE` because the program was lost. The next use asks again.
3. `kira-service`: `Ctx::door("DoorKey.Read", …)` works once the program said hello, before `DoorLife.Start` was sent, and has
   no time limit. App calls still wait for Start. After a restart, Start is sent again with the kept key.
4. A check "does `kira.db` hold a sealed value": `secret_values.value`, `connections.mask_correlation_key`,
   `api_variable_history.secret_value`, `environment_variable_history.secret_value`; only tables that exist, so it still works
   after P1023. Not empty counts. A failed check counts as yes. It becomes `mayCreate`.
5. `P1018.md` says of an item with wrong length "deleted and made new". Not on either route: an existing item is never changed or
   deleted. A new one is made only if none exists and no sealed value does.
6. Keychain codes: -128 is `refused`, -25308 is `locked`, everything else, -25293 included, is `failed`.
7. Reason text per state, in Rust, for both routes. It goes into `DoorLife.Start`'s `store.reason` too.
8. Key stays in `Secret` from `kira-wire` or the zeroed type, and out of logs, errors and panics.
9. Does P1018 still land a direct keychain reader? It has no caller while the fallback is the route. If it stays out, whoever
   takes the direct route later writes it.
10. Open, for the owner through the orchestrator: item missing while sealed values exist (home copied to a new Mac). Today the
    user enters passwords again under a new key. With rule 5 the store stays unavailable and nothing can be entered. A way out
    needs the user's yes to a new key, in the app. Name the phase that builds it, before owner trial 1.

### P1006, owner's Mac session

For the agent that edits `P1006.md`: add a step right after step 5 of the owner's list. Untested so far: `kira-data`, which reads
the key in the fallback, may prompt too.

- Step: button "Read key through Go". Click "Allow", not "Always Allow". Note how many prompts came and which name they
  showed. Press it again and note whether it asks again. Quit the app, open it, press it once more and note the same.
- Needs: a command of the trial's Go peer, a separate program signed ad hoc in the bundle as `kira-data` will be. It queries the
  real item read-only with `go-keychain` and prints state, code and length only. No add, update or delete of the real item:
  the source test that checks this for the app covers that command too. `secrets.New` must not be used: it can replace the item.
- Needs a new CI run of job `trials` and a new artifact before the session.
- Result table: a line "real item, read by a second Go program", open, Owner. If neither this nor the Rust read works, P1022
  waits for the owner.

### P1006, owner's Mac session dropped

The owner dropped it on 2027-01-01, with job `trials` and the Mac test app. This replaces the request above and point 12 below:
nothing in P1006 waits for the owner. Code of the trials: git history, `f80264517c`.

- For P1022: the storage key on macOS comes from `DoorKey.Read` (P1016, Key fallback). No check decides for the direct read,
  and no check holds the phase. Neither route has read the real item yet. The P1022 row and the keychain line under
  `SPEC.md` "Data and upgrade" still name the check: read them by this line.
- For P1027: Touch ID takes P1006 T7's fallback, the same calls in a small Objective-C file built by `cc`; if the system
  refuses an ad hoc signed app, the app asks for confirmation itself. The sheet was never shown.

## Session 1

Cross-plan resolutions for P1018, P1019 and P1020. They win over the plan text.

1. `kira-config::palette` (P1020) is dropped. `kira-base::palette` owns the list; `kira-config` calls it.
2. P1020's config texts use the generated structs in `kira_messages::text::backend`, not `(key, params)`.
3. P1020's file guard drops the `kira-service/src/log.rs` entry: the sink moves to `kira-log`.
4. `SecretSource` and the secret rows are implemented in P1035. P1020 defines the trait. P1020's table naming P1018 is
   wrong.
5. Ledger row `textloss.TestLost` moves from P1019 to P1024. The ledger is updated.
6. Wave 3 may hold unused port code when the plan names its first later caller. P1021 checks that list (`SPEC.md`).
7. P1018 asks for: the door call seam in `kira-service/src/door.rs`, which session 2 agrees (P1016 and P1022 connect the
   Go program), and the `stopAfter` test option.
8. Writer order. Step 1: P1019 streams B then C (one writer), P1019 stream A (one writer), P1020 A then B (one writer).
   Step 2, after step 1 lands: P1018 streams A, B, C (three writers).
9. P1020's config text call is not in its opening commit: `kira_messages::text` arrives with P1019 stream C. P1020
   stream B writes the message builders in `kira-config` after C lands.
10. Opening commits declare a library only where opening code uses it: `unused_dependencies` is denied, so a skeleton
    cannot list one. Each writer adds its libraries (workspace `Cargo.toml`, crate manifest, `Cargo.lock`) with the first
    use. On a `Cargo.lock` conflict take the remote file and run `scripts/cargo.sh check`.
11. Door seam, as agreed with session 2 (its P1016 answers below or above hold): a door notice arrives as a channel
    `Door<Group>.<Method>`, handled in wire order, not as a call. P1018 to P1020 never touch `data.db` or `data.lock`.
12. P1006 stays blocked on the owner. P1018's keychain work does not wait for it. It uses the fallback: the Go program
    passes the key over the pipe. `P1018.md` does not describe that fallback yet.

13. To session 2: none of the workspace dependencies your P1017 bullets list are declared by P1019's opening commit,
    path dependencies included. Cargo builds with an unused entry but warns `unused_workspace_dependencies`, and
    `scripts/cargo.sh lint` denies warnings, so every crate's lint would fail until the first use. Add each entry, at the
    version you list, in the commit that first uses it. `tokio` feature `test-util` goes in the crate's
    `[dev-dependencies]` line only. `kira-base::uvarint` is in the opening commit.
14. For the P1019 stream A writer: in `kira_process::run`, `Stdin::File` and `Sink::File` take the file by value, and
    `run` drops its copies right after the start (P1017 passes pipe ends and needs the end of file when the child
    leaves). Tell session 2 when `run` is on the chapter branch.
15. P1020's opening commit has no `edit_yaml`: a signature needs a placeholder body, which `lint:skips` refuses
    (`unimplemented!`) or which would be a stub. The one P1020 writer writes `yaml/` before the code of `folder.rs` that
    edits: `edit_yaml(text: &str, edits: &[kira_wire::configfs::Edit]) -> Result<String, EditError>`.
16. P1018's opening sets a database file's mode with `std::fs::set_permissions` in `kira-svc-store/src/open.rs`. P1020's
    file guard bars `std::fs` in `kira-svc-*`: its writer lists that file, or gives `kira-files` the call and moves it.

17. P1018 stream A, door seam as built (`kira-service/src/door.rs`), for P1016 and P1022:
    - A service answers a door method with `Registry::door` and takes a notice with `Registry::door_channel`
      (`BuildError::Door` for a name that is no door). The program's calls are answered while `DoorLife.Start` is
      pending. Notices run one at a time in wire order.
    - A call to the program is `Ctx::door(method, args)`, `E_UNAVAILABLE` with no program. `Doors` is passed as
      `Options.doors` and `Config.doors`.
    - Nothing in Rust sends `DoorLife.Start` yet. Its sender (P1022) calls `Ctx::door(DOOR_LIFE_START,
      door::LifeStart { .. })`, takes `store` from stream C's secret store status, and sends it again after each
      restart before app calls pass (P1016/P1022, in the relay).
18. P1018 stream A, left for the join: `kira-svc-store::maintenance::reclaim` has no caller until the op log rows
    settle (stream C); loading the settings and setting the log level after the open waits for stream B
    (`OpenError::Settings` is there).
19. The plan's "limit between copy and step" has no value on the old homes: every step writes less than the copy
    holds. `TestCommandOnAFullDisk` leaves the copy with `upgrade.stopAfter` and then limits the step.

20. Answers to session 2's "Storage key through the Go program", by ask:
    1. Done. `KeySource::read` is async, has no time limit and answers a `KeyAnswer` (`Ok`, `Missing`, `Refused`,
       `Locked`, `Malformed`, `Failed`); an error is a fault of the call. P1022 writes the source over `DoorKey.Read`.
    2. Done. One read for all callers, kept, unavailable answers too. A failed call is not kept. The read runs on
       `Ctx::detached`, so a caller that stops waiting cancels no prompt.
    3. `Ctx::door` already has no time limit and waits for no `DoorLife.Start`. Holding app calls until Start, and
       Start again after a restart: P1022, with the sender of entry 17.
    4. P1022, with the source: `mayCreate` has no receiver before it. It reads block tables from Rust, so that phase
       settles the exception from the block's table rule.
    5. `P1018.md` corrected. Rust writes no keychain item.
    6. Codes become states where the item is read: the Go side, P1016 Part B. A direct reader maps them the same way.
    7. Done. One text per state in `backend.core.secrets`; `Failed` keeps today's. `Secrets::status` carries it into
       `store.reason`.
    8. Done. `Key` is zeroed and prints as hidden. The wire `Secret` string of the answer is not zeroed.
    9. No direct reader, and none is planned: the owner's Mac check was dropped, so the route is "Key fallback".
    10. Decided by session 1 under the owner's standing go-ahead: yes. With sealed values and no key item, the app asks
        to create a new key; the user then enters passwords again, as today. P1022 builds it, before owner trial 1.

21. Guard widened on the owner's approval: `gpui-settings-write` skips `crates/kira-svc-*/`, which register the
    settings write; the screen side stays guarded. P1021 and the chapter close review it.

22. Close of P1018 to P1020. Left for later phases, none of it a guard or test change:
    - P1022: move `internal/storage/testdata/schema.sql` to the Rust side. `kira-svc-store/tests/schema.rs` reads it from its Go
      place until the Go storage tests go (`P1018.md`, "For later phases"). Its ledger row now names P1022.
    - P1035: `SecretSource` over `secret_values` (entry 4). P1054: `embedded.Service` (`P1020.md`). Both rows of code stay Go
      until then.
    - P1019's "Done when" asks for one crate in `UNSAFE_ALLOWED`. `kira-process` needs none: `process-wrap` starts the
      session. The list stays empty.
