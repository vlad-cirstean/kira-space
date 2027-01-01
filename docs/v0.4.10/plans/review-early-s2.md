# Early review, stream 2: sandbox, agent hooks, host shipping, row move, runner redaction

Base `5442f94dc1` (parent of `419694c624`, the first early commit of this area), tip `0ac610cdea`. Area:
`kira-svc-sandbox`, `kira-svc-agenthooks`, `kira-local-http`, the hook codecs of `kira-svc-agents` (`claude/hooks*`,
`opencode/hooks*`, `lanes.rs`), rule N34 in `scripts/check-conventions.ts`, `kira-svc-hosts/src/ship.rs`,
`kira-svc-datamove`, and the redaction in `kira-runner-proto`. None of it is wired yet.

Findings come from reading each file beside its Go original, the hyper 1.13.1 source, `primitives.md`, `families.ts` and
`codegraph_explore`. No build, lint, test or seeded break was run. Nothing here ran on macOS.

Count: 2 important, 8 minor. Crates are in `apps/kira-space-gpui/crates/`.

No finding in: the profile text and its rule order, the owner policy, host names and the allowlist, launch flags and
environment, the denial hub, log parsing and restart waits; the proxy's refusals and token check; hook admission (method,
terminal, token, body limit), close order, settings merge, pruning, event tables and answers; rule N34 (only the whole
quoted value passes, and its tests hold near misses); the row copy, compare, delete, lock and rename order; which files
shipping may read (links, databases, keys); the redaction. `shown!` covers every type that carries an environment,
content, output or a token, `tests/redaction.rs` fails on a message without an entry, and the daemon's `GIT_` refusal
names the variable only.

Same as Go and known, so not counted: the hook shim passes its token on curl's command line, where `ps` of the same user
shows it. Hook connections close after 10 s idle (Go: 120 s), a choice of the plan.

## Important

### 1. A hook is lost when the agent stops waiting for the answer

`kira-svc-agenthooks/src/endpoint.rs:112` (`connection`) and `delivery.rs:90` (`take`). Decode, answer and enqueue all run
inside hyper's service future. Without `half_close` (`kira-local-http/src/serve.rs:35`) hyper reads for EOF while the
service runs (`mid_message_detect_eof`), ends the connection with an error and drops that future. The shim's curl gives up
after 3 s (`shim.sh:48`), the OpenCode plugin after 2 or 3 s. The event is queued only after the answer (`delivery.rs:125`).

Failure: at a `Stop`, `Answerer::stop` takes longer than 3 s (busy database, slow disk, machine just woken). curl
disconnects, `take` is dropped at its await, and the `Stop` never reaches `Events`. The session shows "working" until
the next event. A `SessionStart` is lost the same way, and so is any event waiting on a full lane. The `Answerer` is also
cut between two of its own steps, so text it already marked as handed over is gone. In Go the handler runs to its end
after the client leaves, and the event arrives.

Direction: run `take` on a future the connection does not own (a job of the hub's driver, as the sandbox's `drive` does),
with the connection waiting for its reply only. Keep the `busy` token on that job, so a close still waits for it. Test:
an answerer that waits, a client that leaves, then the event is delivered.

### 2. The sandbox proxy has no address race and no connect limit

`kira-svc-sandbox/src/proxy.rs:71` (`Direct::dial`). `TcpStream::connect((host, port))` tries the addresses one after
another, each until the system gives up (about 75 s on macOS). Go's `net.Dial` starts the other address family after
300 ms.

Failure: the network announces IPv6 but drops it, as with many VPNs. The model API has both kinds of address. Every
`CONNECT` of a sandboxed agent hangs 75 s or more before IPv4 is tried, and the CLI gives up first. The agent cannot work
with the sandbox network on, though it does without the sandbox. Go works there.

Direction: connect through `hyper-util`'s `HttpConnector` (a dependency already; it races families after 300 ms) with
`enforce_http(false)` and a connect timeout. `kira-svc-docker/src/engine/connector.rs` wraps its dial in `DIAL_TIMEOUT`;
use the same limit.

## Minor

3. `kira-svc-agents/src/claude/hooks/decode.rs:83`, `:120` and `opencode/hooks.rs:52`. `serde_json::from_slice` refuses a
   lone surrogate escape and bad UTF-8 in a decoded text. Agent CLIs cut text by UTF-16 units, so
   `last_assistant_message` or `prompt` can end in `\ud83d`. Failure: that `Stop` gets 400 and the session stays
   "working"; Go reads U+FFFD and delivers. `primitives.md` names `kira_base::json::go_readable` for JSON that JavaScript
   wrote. Direction: decode `go_readable(body)` in both codecs, with one test of a cut emoji.

4. `kira-svc-sandbox/src/runtime.rs:147` (`shell_path_prefixes`). A second login shell probe beside
   `kira_process::user_env::probe_env`, the owner in `primitives.md` ("Login shell and its environment"). The copy lacks
   what the owner has: a marker before the value, a session of its own, and an instant kill. Failure: a start file that
   prints text without a line end glues it to the first `PATH` entry, which is then no absolute path, so that toolchain is
   unreadable in the sandbox. With Kira started from a terminal, the interactive shell may take or wait for that
   terminal. Direction: give `probe_env` the caller's environment and limit, and read `PATH` through it. Add a guard for
   `-l -i -c` outside `kira-process` if `lookup.rs` can use the same seam.

5. `kira-svc-datamove/src/lib.rs:94` and `:131`. The checkpoint after the commit runs only in the process that moved the
   rows. Failure: the app is killed after the commit of step 156 and before `finish`. The next start sees 156, `prepare`
   returns early, `finish` has nothing prepared, and the program changes `data.db` while the commit sits unsynced in the
   WAL of `kira.db`. A power cut then brings back version 155, and the next start moves the newer `data.db` aside and
   copies the old rows. Narrow, yet it is the case the comment in `finish` guards. Direction: run the checkpoint at
   version 156 and above too, before the program starts.

6. `kira-svc-datamove/src/existing.rs:14` (`FILES`, used by `aside`). The WAL is renamed before its database. A `data.db`
   of version 2 or more returns from `judge` before any connection folds its WAL. Failure: a kill between the renames
   leaves `data.db` without its committed WAL rows. The next start judges what is left: with no rows in the main file it
   is `Empty` and deleted, and `backups/` holds a WAL without a database. Direction: link or rename in an order that a
   next start can finish (take an unfinished `backups/data-*` folder first), or never delete as `Empty` while a backup
   holds a lone WAL.

7. `kira-svc-sandbox/src/policy.rs:500` (`under`). With `root` = `/`, `strip_prefix` leaves no leading slash, so nothing
   counts as inside `/`. Failure: an allow or read entry `/` passes `Guard::covers`, though it covers the keychain and
   the agents' config, and every narrower parent of them is refused. The rule text then depends on later denials only.
   Same in Go. Direction: treat `/` as the parent of every absolute path, with one test.

8. `kira-svc-sandbox/src/watcher.rs:253` (`dispatch`). Each chunk of log output with a denial lists every process of the
   machine, synchronously: two system calls per process (`kira-os/src/procs/macos.rs:67`). It runs on the one `drive`
   future that also relays all proxy tunnels (`enforcer.rs:356`). Denials of other apps count too. Failure: a tool that
   probes thousands of refused paths, or another app's storm, stalls the agents' API streams. Go asks for one parent at
   a time. Direction: ask `Processes` for one parent, and stop at a watched root; or keep the list for a second and read
   it with `spawn_blocking`.

9. `kira-svc-hosts/src/ship.rs:55` (`unquoted`, used by `settings`). The status line command is `'<shim>' statusline`
   (`kira-svc-agents/src/claude/hooks.rs:112`). Trimmed of quotes at its ends it is no path, so it stays the desktop's
   path. Failure: in a container the status line program does not exist, so the line is empty and the session reports no
   usage. Same in Go, where only runners on this machine are tested. Direction: in a `command` string, replace a leading
   quoted path and keep the words after it; test with the document `claude/hooks.rs` writes.

10. `kira-svc-agents/src/opencode/hooks.rs:16`. `PLUGIN` is read from `internal/harness/opencode/hooks/plugin.js`, a file
    of the Go tree, while the Claude shim beside it is its own copy. Failure: removing the Go package breaks the Rust
    build, and N34 never scans the text that ships. Direction: keep the file in the crate, and a parity test until the Go
    package goes.
