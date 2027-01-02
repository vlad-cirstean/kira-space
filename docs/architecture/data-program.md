# Data program

`kira-data` (`apps/kira-space/cmd/kira-data`): the Go block (database tools, API client, database MCP server) as its
own program, the only Go the app ships. The Rust backend starts it (`kira_assembly::data_program`) behind a relay
that starts it again when it dies; `kira-headless` takes the same path. Below, "core" is that backend. Doors:
package `door`.

## Over the pipe

- Sidecar protocol, nothing else. The core's calls are bound `Door*` services; app methods and the engine stream pass
  through beside them (`doorwire`).
- The block's calls are host calls, one message each. Cancel crosses both ways. A cancelled door call cancels its
  handler's context and is still answered, with what the work got by then; a cancelled host call gets no answer.
  The program waits 3 seconds for that answer on `DoorGit.Run` only, so its handler returns what git printed within it.
  Without a core a call fails with `E_UNAVAILABLE`.
- Notices travel as events on channel `Door<Group>.<Method>`, never as calls: the event lane keeps their order, also
  against push events. The core handles them in order and passes none to a window.
- An approval over the message limit is not sent; the program denies it.
- The backend owns the agent texts, the approval queue, the desktop notes and the user environment: one login-shell
  probe per run, cancelled at quit, answered on `DoorUserEnv.Get`; terminals and config sync keep the process
  environment. `DoorLife.Start` carries the text
  overrides and `DoorTexts.Changed` each change after it. Losing the program drops its approvals and prompts.

## Start and stop

- Only `DoorLife.Start` and `DoorKey.Read` are answered until Start finished; other calls wait. The core answers door calls while Start is
  pending.
- Start opens the log folder of the home, takes `data.lock` (tried for 10 seconds, as the program before can still be
  closing), opens and migrates `data.db`, builds the cipher, then the block.
- A failed Start answers its error to every later call. The program does not end by itself; quit still works. A second
  Start is refused with `E_CONTRACT`.
- `DoorLife.Stop`, quit, a closed pipe and a signal stop the block once, then close the file and the lock. A block
  still closing after 8 seconds loses both, so the successor's wait always covers the stop.

## Key

- `DoorLife.Start` carries the 32 raw bytes in base64, and the core's secret store status. An unavailable store sends
  no key; saving a secret then fails.
- The program reads the keychain only to answer `DoorKey.Read`, before Start, and hands the key to the core. The block
  never reads it. The program never reads `KIRA_INSECURE_SECRETS`, and never changes or deletes an item. The key is in
  no argument, environment variable, file, log or error. Its bytes are cleared once the cipher is built and once
  `DoorKey.Read` answered; Go cannot clear the string copies of the messages.
- `DoorKey.Read` may wait on the system's prompt. It answers a state (`ok`, `missing`, `refused`, `locked`,
  `malformed`, `failed`) and the key only for `ok`. Once Start began it fails with `E_CONTRACT`.
- A new item is made only when none exists, the core says `mayCreate`, and `data.db` holds no sealed value. An
  unreadable `data.db` counts as holding some.
- `kira-data` is another program than the one that made the item, so macOS may prompt under its name, likely once per
  build (inferred from code-hash access, not measured).

## Files

- `data.db` (mode 0600): the block's tables and its rows of `secret_values`, `config_last_valid` and
  `runner_grants`. `ade_db_audit.task_id` has no foreign key there, as tasks are the core's. Steps in
  `datastore/migrations` number from 1. The file is at `schema_version` 1 after the baseline.
- The upgrade of `kira.db` to 156 creates the file from the baseline and copies the rows before the program starts
  (`kira-svc-datamove`, which includes the baseline's text: never edit it, add a step). A home without one gets it at
  Start.
- `data.lock`, and `logs/data-<date>.log` with the app log's rules and sweep.

## Links across the two files

- A removed connection, tab or task reaches the other side as a message, sent after the commit and never awaited by the
  save: `DoorConnections.Removed` to the core, `DoorRemoved.Tabs` (after a tab save or a window delete) and `.Tasks` to
  the block. Nothing in the Rust backend deletes a task yet, so only the clean-up covers those.
- A tab kept out of storage (private) loses its row but is not closed: `TabsService.Save` names it (`privateIds`), and
  nothing tells the block, a window delete included.
- A lost message is caught by the clean-up of the next launch: after the first Start of a run the core sends
  `DoorLife.Reconcile` with its live ids, the answer names the live connections. Never after a restart of the program
  or of a backend whose windows stayed open, when a tab whose save failed may be open without a row. Not in a run that found `data.db` missing either: its
  connections are unknown, not gone. Each side drops only ids it listed before the other side was asked: the block
  lists its tab and task ids in Start.

## Test builds

- Flow tests drive `kira-headless`, which starts this program (`--data-program`).
- A `kiratest` build reads the block's part of the options document, binds the block's `Test` calls, and answers
  `DoorKey.Read` with the development key without touching a keychain.
