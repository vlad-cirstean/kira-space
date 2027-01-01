# Known open items

Known open items: real, currently-true limitations, one list.

## Known open items

- **GPUI: three library crates are patched (P959).** `gpui` is 0.3.0, `gpui-component` and `gpui-base` are 1.1.0, plus the patch files under `apps/kira-space-gpui/patches/`, wired by `[patch.crates-io]`. Drop a patch when a release covers it.
- **GPUI seam: four big results in flight delay small calls past 2 ms (P958).** With four 1 MiB file reads in flight on an idle 4-core Linux box, an empty call's p95 is 4.6 to 5.6 ms (p50 0.7 to 0.9 ms); with one it is 0.5 to 0.6 ms, idle 0.2 to 0.4 ms (2026-12-26, five runs). The cost is per result, spread over Go (producing and encoding it) and Rust (decoding it): CPU contention, not profiled; `GOGC` and `GOMAXPROCS` did not help. The latency test holds four in flight to 10 ms and one to 2 ms (`crates/kira-backend/tests/sidecar/latency.rs`, `--nocapture`). Beside a heavy build (load about 20) it fails: four in flight 11 to 22 ms, one in flight up to 8 ms in single rounds.
- **GPUI: the review window file list scrolls over its limit (P965).** `gpui/review.spec.ts` `review-files-scroll` p50 21 to 26 ms against 16 on Linux (software GPU, release test host), max about 35 ms against 80. An earlier run recorded 9.2 ms. Analysis found nothing avoidable; limit unchanged, macOS unmeasured.
- **GPUI: a 5 MB diff holds about 330 MiB (P971).** `bench-gpui.sh` `diff-split` and `diff-unified` RSS 328 to 331 MiB on Linux (limit 430), about 125 MiB over `editor-small` (203 MiB). About 117 MiB of that is live heap, mostly in the patched `gpui-component` `DiffState` and the overlay colours of `DiffView`; neither is narrowed further. Opening peaks at about 590 MiB. macOS releases no freed heap and is unmeasured. `editor-large` on 5 MB held 444 MiB when last measured (P965 Part 1).
- **GPUI: a textarea with hidden text shows no caret or selection, and its dots do not scroll.** The dots are a sheet over the editor, whose own layout follows the real characters, so its caret would not sit on a dot. Affects the paste panel with text hidden.
- **A transformed environment secret is not masked in a bound script (P862).** The masker matches the secret value verbatim; a script that base64-encodes or splits it prints it unmasked in the run log.
- **The complete flow suite has no CI job.** `test:flows:complete` (`KIRA_FLOW_COMPLETE`) runs only by hand. PR CI's `test-matrix` job runs the other container packages and the complete adapter matrix (`KIRA_TEST_MATRIX`).
- **A long exec run cannot be stopped from the phone (P776).** Stop lives in the desktop Operations panel and status bar; mobileweb has no ops panel. The time caps still end the run.
- **`ade_tasks.color` CHECK still allows 0-19 (P764).** The store holds 10 slots; Go guards the patch and create paths. Tighten to `BETWEEN 0 AND 9` the next time `ade_tasks` is rebuilt. A direct write of 10-19 would paint as slot modulo 10.
- **A proof screenshot over about 48 MiB cannot be saved or copied to a folder batch (P1013).** The PNG goes as base64 in
  one call, and the app refuses a call over 64 MiB (`kira-backend` `CallError::TooLarge`). `ProofService`'s own 64 MiB
  image limit is never reached. Read from the code, not seen in the app.
- **An HTTP response over about 64 MiB fails (P1021).** The body goes back in one result, and a result over 64 MiB is
  refused (`internal/sidecar/server.go` `sendResult`, `kira-backend` `MAX_JSON_MESSAGE`), whatever `api.maxResponseMb`
  (up to 2048) allows. `httpflow` `TestBodies/200_MB_body_under_a_raised_cap`, complete suite only, is red for it.
- **A window move followed by a quit within 300 ms loses the new bounds (P1001).** `shell.PersistBounds` debounces the write and quit does not flush it. Seen in the wire harness; not checked in the real shell.
- **A refused global shortcut shows raw JSON as its reason (P1010).** `internal/shell/hotkey.go` puts `err.Error()` into
  `HotkeyState.Reason`, and for a refusal from the shell that is the wire error's JSON text.
- **Tab drag-out is off on Linux Wayland (P722).** No global window position exists; the tab menu moves tabs there.
- **The GPUI app package is not checked on a Mac (P967).** v0.4.7's `install smoke (macOS)` passed install, start
  and self-update on a runner. Update and reopen, keychain prompt, file handlers and `test:claude:db` are not checked
  by hand. The signed app is unchecked without the unsigned-executable-memory entitlement (P972), and the P973 text
  weight, keychain prompt wait and trackpad axis hold cannot be proven on Linux. Delete once checked on a signed Mac
  build.
- **macOS keychain access stays in the backend (P973).** Its prompts are not in the name of Kira Space. The move to
  the app is on hold for the owner's backend port.
- **Cross-window tab drop is unverified on real macOS, Windows and Linux X11 (P722).** Manual checklist in the P722 plan.
- **A truncated hold loses output (P722).** Over 1 MiB produced while a terminal moves drops the middle; the target shows a notice.
- **Overlapping windows resolve to the most recently focused (P722).** No z-order API exists.

- **A user's editor save can land as an agent's (P703, P994).** It does when an agent's tool window is open or the agent has no hook signal; with several, its session is unknown. In an unwatched task, or after dropped events, the user's edits since the grant land the same way. Any other outside save is unapplied and in `fileErrors`.
- **Non-NFC file names on Linux are reported in NFC (P699).** `fswatch` reports Clean, NFC paths; the backend watches the on-disk spelling. A task file or watched folder whose on-disk name is NFD on Linux (a macOS-made archive) is reported under a spelling that does not exist there, so its task-file pass fails to read it. macOS is unaffected (APFS is normalisation-insensitive).
- **Temporary variables: non-secret values are not masked when a server echoes them (P678).** Only secret entries are masked in a response; a plain value a server returns reaches the agent. The same holds for a value bound into SQL: a database echo in rows or an error message is not masked (P680).
- **Orphaned connection secrets (P670).** Deleting a connection, or removing its `password:`/`uri:` line, leaves the sealed value in `secret_values`. No UI deletes it.
- **Agents and Scripts CPU misses short-lived subprocesses (P650).** CPU is a per-pid delta between two 5 s ticks, so a pid born and reaped between ticks (git, rg, test-runner children) adds nothing; Agents can read near 0 % while many such children run. Adding reaped children's CPU (`cutime`/`cstime`, `ri_child_user_time`) is unsound: a long-lived descendant already counted live would be counted again when its parent reaps it, a spike of its whole lifetime CPU in one window. A sound fix needs per-process exit accounting, not a sampler.
- **Concurrent-edit guard is partial (v0.3.13 decision 3).** Mongo whole-document replaces also carry the loaded body (`expect.$document`) and refuse a changed document with `E_CONFLICT`.
- **Grid concurrent-edit guard is partial (v0.3.13 decision 3).** Update and delete ops carry `expect` (the loaded values of edited columns); the engine adds them to the WHERE clause and answers `E_CONFLICT` when no row matches, and the grid asks before resending without the guard. Only postgres, sqlite and mysqlfamily guard, and only number, text, boolean and temporal columns. json, binary, other types and truncated cells are not compared.
- **Definition DDL gaps, Postgres (v0.3.13).** The composed DDL omits triggers, row-level security policies, grants, ownership, storage parameters, tablespaces and non-default column collations, so running it in an empty database does not recreate those. Columns, defaults, identity and generated columns, primary, unique, check and foreign keys, indexes (partial, expression, descending) and comments round-trip (`definition_ddl_test.go`).
- **Definition DDL gaps, SQLite (v0.3.13).** The DDL is `sqlite_master` text for the table plus its explicit indexes. Triggers are omitted, and CHECK constraints show only inside the table text (no catalog). Views and the objects other tables depend on are separate definitions.
- **Redis edit is string-only (v0.3.13).** Hash, list, set and zset values cannot be edited in the grid.
- **SQLite tables without a primary key refuse keyed writes (v0.3.13).** Rowid tables are read-only in the grid by design.
- **Grid mutate errors do not name the failing op (v0.3.13).** A multi-op commit that fails reports the message, not the op index.
- **MySQL `CALL` returns the first result set only (v0.3.13).** Extra sets are dropped.
- **Mongo console parses numbers as doubles and has no cursor chain (v0.3.13).** `.sort().limit()` is unsupported.
- **Kafka and SQS composers send one message with a required body (v0.3.13).** No FIFO group or dedup fields, no batch.
- **Browse offset paging can duplicate or skip rows (v0.3.13).** Rows inserted or deleted ahead of the cursor shift the offset window.
- **Moving a request between collection files is not journalled (v0.3.13).** A crash between the write to the target and the delete from the source can leave the request in both files.
- **`create_task` has no duplicate guard (v0.3.13).** A second orchestrator pass can create a child with the same title under one parent; with `agent.confirmTaskCreate` off (default) no open-request cap applies.
- **In-place container edit is partial (v0.3.13).** It stops at the first failed step and keeps earlier ones; the error carries `step` and `applied`. No rollback.
- **A fetched but not integrated remote branch shows no state beyond ahead/behind (v0.3.13).**
- **`wget <url>` in the API import dialog parses as URL `wget` (v0.3.13).** It gets a `multiple-urls` warning; only the paste path checks `looksLikeCurlCommand`.
- **Review marks stay `full` after a content change (v0.3.13).** The file carries `changedSinceReview` instead of resetting to unreviewed.
- **ADE SQLite reads queue behind writes (P622).** `internal/sqlitex` opens one connection (`SetMaxOpenConns(1)`), shared with Kira Studio, so every read waits for any write in flight. A read pool needs a read-after-write audit of every repo method and a rollback switch. P622 cut the reads and writes that queued most (board snapshot, deferred marks, log trim, runs index). Delete once a read pool ships.
- **Board history rides the board wire (P622).** `adewire.Board.History` ships every archived task with each board read. The desktop reads it from the board answer (`kira-ade` `plan/jump.rs`, `finder.rs`), so a lazy query of its own is a contained follow-up (backend and client together). Delete once history has its own query.
- **A state switch or rename holds `taskMu` across a git read (P623, P775).** `followRow` takes the row's task lock, then reads `BranchInventory` under it. No path holds the task lock across a git write or a network call. The read also takes `repoMutex` (`lockedInventory`; order task lock then repo lock). Delete once the inventory read moves out of the lock with a re-check.
- **`TestDbMcpBrowsePreferredThroughClaude` is flaky (P623).** Real-claude suite: the model sometimes calls `run_query` instead of `browse_table`; it also fails on the pre-chapter base. Fix is tuning the Studio DB tool descriptions. Delete once the test is stable.
- **Config sync repos.** Deactivation is per shared unit, not per target repo. A local `environments` list loses its comments on a combined write. An origin change on a registered repo is seen at the next refresh, not live.
- **Config sync validators.** `connections`, `api`, `runs` and `workflows` get the generic gate (YAML parse, credential scan) on shared files; their decoders are package-private, so a malformed file that parses as YAML reaches disk and the module's loader flags it on reload. Agent, steps and prompts validate with their own decoders.

Kept only while genuinely open — delete an item the moment it's resolved, never mark it done in
place. `docs/WORKING_AGREEMENT.md` states the process rule; this is the list itself.


- Masked browse (P535): a filter value containing `;` fails the statement classifier and is refused while the plan check is on. An unfiltered browse of a table past the row threshold is refused as expensive, as `run_query` is. Masking matches by column name, as everywhere. Paging is offset only, to offset 100000. ClickHouse and tables with no primary or unique NOT NULL key page without a stable order (`stableOrder` false). A masked browse adds no order of its own, but with no sort an engine often returns rows in stored order, which can be the order of a masked key.
- Column review (P534) withholds by name, so a renamed column counts as new and a reviewed column also withholds a new one of the same name. `run_query`, scripts and ops are not checked.
- A masked browse cannot see JSON kept in a plain text column, on any engine: a rule matches the column's own name only.
- A MongoDB browse under a plain-name mask rule, or one reaching into `_id`, has no order: `_id` can be a document holding that field and nothing says whether it is. Pages can repeat or skip documents.
- **External approval origin names the MCP client only (P520).** The origin line shows the client name for external clients; session steps carry their own identity (P548). The working directory is not sent, so it cannot be shown or verified. Delete once the CLI reports it.
- **Audit trail covers session servers only (P547).** The external `kira-studio` server and ad hoc sessions without a task record nothing. Delete once external clients carry a task identity.
- **Mermaid syntax is checked only in the proof window (P541, P794).** Go checks each fence header and the safety rules, not the grammar. The agent learns of a parse error only if the user reports it. Image nodes (`@{ img: ... }`) are accepted and stored but not drawn: the window shows "Loading error." and the source.

- **A branch rename (followed from git, or UI) does not migrate `review_session` rows or stored artifact URLs (P517).** They keep the old branch name; orphaned review sessions clear at the next review start. Delete once rename rewrites both.

- **Removed review lines miss oversized deltas (P499).** A reviewed file whose snapshot-to-current patch exceeds `MaxPatchBytes` has no parsed hunks, so no removed lines are captured for it. Delete once capture diffs without the patch cap.
- **A run file deleted outside Kira leaves its folder (P472).** Deleting `<id>.yaml` in an editor drops the row and its secrets, but `<home>/automations/<id>` stays. Delete through the Runs panel removes it.
- **Agent context rests on a hidden Claude flag (P452).** `--append-system-prompt-file` is absent from `claude --help`. A CLI that drops it fails the launch loudly. `TestAgentContextHeadless` catches it. Studio has no context editor; edit the file in an editor.
- **Agent settings secrets show in a live terminal (P453).** Only headless smart script output is masked. A TUI that echoes its env or a hook that prints a secret shows it in the tab and the Space phone terminal ring, as for script secrets below.
- **Project statuslines are not chained (P453).** A project `.claude/settings*.json` statusline never ran under Kira (flag settings outrank it); the user statusline comes only from `claude.status_line`. Import brings the user's.

- **Exported hooks run twice with hermetic off (P454, P455).** Hermetic launches skip the user's config, so an exported hook runs once. With `agent.hermetic` off the user's config still loads and the hook also runs from `settings.yaml`.
- **Managed config cannot be isolated (P455).** An admin-managed policy config still loads under hermetic launches, for both providers; the CLIs read it by design.
- **Sign-in kept in user config breaks under hermetic (P455).** Claude or OpenCode credentials held in a user config file, not the CLI's own store, are not seen by a hermetic launch. Workaround: sign in through the environment (a key the shell exports) or turn `agent.hermetic` off. Kira adds no passthrough keys.
- **Shell profile exports override hermetic env (P455).** A login profile that exports `CLAUDE_CONFIG_DIR`, `ENABLE_CLAUDEAI_MCP_SERVERS`, or an OpenCode layer variable Kira sets (`OPENCODE_CONFIG_DIR` included) wins over Kira's value on Claude. OpenCode words ride `/usr/bin/env` after the profile, so they win except `OPENCODE_CONFIG_DIR`, which the hook plugin sets later.
- **Studio has no hermetic switch (P455).** Studio is always hermetic. Space edits `agent.hermetic` in Settings, Agent.
- **OpenCode theme and keybinds do not apply under hermetic (P455).** `~/.config/opencode` is not linked, so theme and keybinds there are lost. Turn hermetic off to keep them.
- **OpenCode still loads `~/.opencode` under hermetic (P455, H-OC2).** The XDG redirect does not move it; probe on 1.19.5 showed `$HOME/.opencode/opencode.json` loads. Kira does not read or move it.
- **Hermetic OpenCode loses new top-level config entries (P457).** The XDG redirect links each `~/.config` entry at launch. An entry a tool creates inside the session (first `gh auth login` makes `~/.config/gh`) lands in the iso dir and goes with it on exit. `XDG_CONFIG_HOME` comes from the app env, else one login-shell probe per process.
- **Global AGENTS.md dropped on Kira OpenCode launches (P457, Q-P454-OC7).** An interactive launch sets `OPENCODE_CONFIG_DIR` for the hook plugin. OpenCode then reads the global `AGENTS.md` from that dir, not the user config dir, so rules there do not reach a Kira session with hermetic off. Adding it to `instructions` needs a config path probe per launch.
- **A user `OPENCODE_CONFIG` and Kira's collide on non-hermetic launches (P457).** `OPENCODE_CONFIG` names one file. Kira's value replaces one in the app env, so the user's custom config is lost. A profile export of it wins over Kira's, since the login shell runs after the env is set: the grant and app `mcp_servers` drop. Fix needs a login-shell probe plus a JSONC merge of the user's `mcp`, and `/usr/bin/env` words for the launch; deferred.
- **OpenCode user skills leak under hermetic (P455, H-OC3).** No env drops `~/.claude/skills` and `~/.agents/skills` while keeping project skills; Kira keeps project skills (Q6).
- **Hermetic OpenCode does not load project `CLAUDE.md` (P455, H-OC4).** `OPENCODE_DISABLE_CLAUDE_CODE_PROMPT=1` is required with the redirect and also drops it. Project `AGENTS.md` loads.
- **OpenCode applies no common hook (P453).** Plugin hooks have no user-command form; the settings view shows each common hook as not applied.
- **OpenCode gets the start brief at launch only.** It reads `instructions` at launch, so `/new` inside OpenCode keeps the launch-time step.
- **OpenCode answer path is unverified (P824, U12).** The plugin awaits the hook reply for `session.idle` (then `client.session.prompt` with the text) and `experimental.session.compacting` (text into `output.context`); the event names, the hook's presence in the pinned version and the SDK call shape are unchecked, no OpenCode binary in the dev sandbox. A wrong guess drops the answer quietly. Delete once a probe confirms or the hook is dropped.
- **Saved script secrets show in a live terminal (P447).** A terminal-run script prints into its live tab and the Space phone terminal ring unmasked; only the run tail and log are masked. A process that echoes its secret shows it there.
- **OpenCode facts without a model key are unverified (P449).** `facts.go` marks each with its probe id: the lost-session error text (U5), the MCP tool permission key `<server>_<tool>` (U7), plugin event names and `fetch` over a unix socket (U12), install paths (U15), the model API host list for network-off runs (U16), and the tool and cost event shapes of `run --format json` (`step_start`, `text` with `part.text` and `step_finish` with `part.reason` are verified). A wrong guess degrades quietly: a lost session reads as a plain failure, a MCP grant may not match, activity icons may stay idle. Run the probes in `docs/DEV_ENVIRONMENT.md` with a key, then fix `facts.go` and delete this item.
- **OpenCode network-off runs reach only the listed model hosts (P449).** The list is a guess; a model on another host fails under the sandbox.
- **OpenCode extra directories ride permission only (P449).** `AddDirs` become `external_directory` allow patterns, not a CLI flag; the OS sandbox profile is the real boundary.
- **Studio has no agent picker (P449).** Only Space chooses the provider per launch and per step; Studio runs the provider its Agent setting names.
- **The OpenCode MCP install command is a snippet (P449).** `opencode mcp add` has no non-interactive local form, so Kira shows a config snippet with a placeholder token the user pastes into `opencode.json` themselves.
- **A reactivated Azure PR stays closed in the index (P423).** Azure has no update time, so the delta walk never revisits it. A re-backfill (account change or schema bump) fixes it.
- **Azure serves no PR head ref (P423).** ADE fetches `refs/pull/<n>/merge` for fork and closed PRs. It is a merge preview and disappears once the PR closes.
- **`az` calls are not in the op log (P423).** Like `gh`. Needs a host category in `oplog`.
- **`ade.changeRequestRepo` has no Azure URL form (P423).** Title-search hits on Azure show no repo label.
- **With hermetic off, a smart run that ticks a user MCP server loads the user's Claude settings (P444).** Claude loads user MCP servers only with the `user` setting source, so the user's permission allow rules, env and plugins apply; hooks are off and only ticked servers plus `kira-space` load. `allowManagedPermissionRulesOnly` in `--settings` does not drop the user rules (CLI 2.1.316). The picker cannot show tool names or descriptions, because Kira no longer connects to user servers; it lists what `claude mcp list` reports and health-checks every server on each call (cached 30 s). Hermetic runs avoid it (P455). Delete if the hermetic switch goes away.
- **An agent's own shell `git` in a non-isolated run is not an app op (P415).** It is the agent's process; only the app's own spawns reach the op log.
- **Mission Control Space switch (P396) unconfirmed on macOS.** Three-finger swipe up moves focus to another Space; code finds no app caller, trace added. Check: set log level `debug`, two Spaces each with a Kira window, swipe up/down 5 times; send log lines within 2 s of each jump (`window raise`, `prompt raise`, `app event`, `window event`) plus macOS version. Delete once the fix lands.
- **Archived ADE data grows without bound (P399).** Archive keeps run and step logs (2 MiB tail each), pinned review sessions and history rows forever; nothing purges them. Every board read and push carries the whole history. No user action deletes an archived task yet and the archived finder lists all history at once. Delete this item once a delete action (cascading its logs) and a paged history read land.
- **Multi-image clipboard is unverified on a real Mac (P621).** The `imageclip` cgo shim and its darwin test (`TestWriteImagesPrivatePasteboard`) have not run on macOS; PR CI `app (macOS)` compiles the shim and runs its `go test -tags imagecliptest` line. Check: `DEV_ENVIRONMENT.md` Mac checklist steps 11 and 12. Delete once the test passes in PR CI and the steps pass on a Mac.
- **The macOS default-app switch is unverified on a real Mac (P332).** No Mac was available: the cgo registry, the document types in LaunchServices, whether a system prompt appears when setting a content-type default, and the UTI of each imported row are untested. Check: install the DMG, run it once from `/Applications`, then `lsregister -dump` lists both document types, Open With lists Kira Space, and the pane's switch changes `mdls -name kMDItemContentType` output.
- **MCP `run_query` mode=read runs on a read-only session, which does not stop every side effect (P329, P527).** The read lane makes the engine refuse data writes, including a write hidden in a function. Postgres still permits `pg_terminate_backend`, `pg_cancel_backend` and `dblink_exec`; MySQL/MariaDB still permits `GET_LOCK` and writes to temporary tables.
- **MCP mode=write vs mode=ddl is not DB-enforced (P527).** Write and ddl share the main connection, so the DB cannot tell them apart. Kira's text classifier refuses a statement more powerful than the declared mode, but a misclassified DDL would run under the write permission.
- **MCP mode=read on MongoDB and Redis is checked by Kira, not the database (P527).** Neither engine has a read-only session. Only a database user with read-only rights guarantees it.
- **A SQLite read lane can create an empty file through `ATTACH` (P527).** mode=read refuses `ATTACH` as DDL, so only a misclassified statement reaches it; the lane cannot write tables into it.
- **MongoDB 8.x/9.x servers are unverified in CI.** Every 8.x/9.x image exits at startup on runner kernels
  6.19-7.0.13 (SERVER-125742; SERVER-136848 for Ubuntu). Test and db-compat max pin `mongo:7.0.45`. Restore an
  8.x/9.x max once runner kernels leave that range. 7.0 support ends 2027-08-31.
- **Sandboxed OAuth token refresh is unverified on a real Mac (P341).** The profile still denies `file-write*` under `~/Library/Keychains`. The legacy file keychain writes `login.keychain-db` in-process, so a `claude` refresh of an expired token from a sandboxed run may fail. `setup-token` is gone, so no supported workaround exists. Check: `DEV_ENVIRONMENT.md` Mac checklist step 9. If refresh fails, allow writes on the login keychain file literals (db, journal, lock) only.
- **The sandbox profile leaves some macOS services open (P287).** The profile allows by default and lists
  denies, so a launchd or XPC service that acts for the agent (for example `launchctl submit`) is not closed
  beyond the listed denies.
- **`~/.claude.json` is writable to a sandboxed agent (P287).** It holds the user's MCP servers; the CLI writes
  it on every run.
- **`~/.claude` root scripts are writable to a sandboxed agent (P292).** Writes to all of `~/.claude` are allowed;
  denies cover only named config files and the extension dirs. A script a user's `settings.json` points at outside
  them (for example `statusline-command.sh`) runs unsandboxed in the next interactive session. An allowlist of the
  subdirs the CLI needs cannot be checked without a real Mac.
- **Toolchain presets grant writes to toolchain binaries (P287, P292).** The Node, Go, Rust and Python presets add
  write paths such as `~/.nvm`, `~/go` and `~/.cargo`, so an agent can replace a binary the user runs later.
  Narrowing the presets to cache dirs is a user decision (P287 plan).
- **Sandbox on Linux and Windows is advisory (P910).** Only macOS enforces the profile. Elsewhere the owner's setting reaches the agent as flags and a note, and the allowlist proxy is a request, not a wall: a process that ignores `HTTPS_PROXY` reaches any host. The board shows `sandboxCoverage` per setting.
- **Smart runs run unsandboxed (P910).** The task sandbox covers a task's TUI sessions, not smart scripts or script steps.
- **The macOS profile and its tests are unverified on a real Mac (P910).** The network allowlist profile, the git common dir rules and `TestEnforceWorktreeInTaskFolder` are vet-checked on darwin only; the macOS CI job does not run `internal/agentsandbox`. Delete once the Mac checklist in `docs/DEV_ENVIRONMENT.md` passes and the package joins the macOS job.
- **A short-lived process of a sandboxed run can lose its denial (P292).** The system-wide denial stream names a pid, and an exited pid is attributed only when its process name matches an earlier denial of the run.
- **Hooks and build scripts an agent edits run unsandboxed later (P287).** Kira's own git operations and the
  user run them outside the sandbox.
- **The sandbox is unverified on a real Mac (P287, P510, P511).** Linux checks the generator and flows only. The sandboxed TUI launch (`$SHELL -l -i -c` wrapper, `Input.ReadFiles`, denial watch by pid) has not run under Seatbelt. Delete once
  the Mac checklist in `docs/DEV_ENVIRONMENT.md` passes.

- **Work outside the runner ends with the app (P279, P701).** Plain shell terminals, scripts with a prompt over 512 KiB, providers that cannot stream output, prepare scripts of host tasks stay local: a quit or crash stops them. The restore dialog resumes the session with `claude --resume`; the turn in flight is lost. Agent terminals survive on the runner (`docs/architecture/runner.md`).

- **Quit discards staged grid edits (P267).** Tab close and dialogs guard unsaved edits; app quit asks only for unsaved file edits. Accepted by the user (P266 decision).
- **Backend and git-core text is English-only (P265).** Accepted by the user. Go errors outside the catalog and `packages/git-core` strings stay English.
- **Claude Code usage limits show only what Kira-started sessions report (P239).** Claude Code sends
  `rate_limits` only for claude.ai Pro and Max plans and only after the first API response of a
  session, so the item reads `Usage: –` until then. A session in another terminal is invisible.
  Unverified on a real Mac build and on Team or Enterprise seats.

- **Desktop notifications are unverified on macOS (P238, P246).** Covers agent notes in Space and
  prompt notifications in both apps. Needs a signed bundle and the user's
  one-time OS permission; a dev build run outside a bundle cannot post.
  The darwin sink compiles only with cgo on a Mac. Linux and `-tags server` builds post nothing.
  Delete once checked on a signed Mac build.
- **Approval focus is unverified on macOS (P338).** Compiled and flow-tested with a fake window
  seam only. Checks on a signed build, with a write
  connection set to prompt: window on another Space; full-screen; another app full-screen; minimised;
  hidden with Cmd+H; last window closed; preview on raises both stages; five requests at once switch
  once; deny and timeout leave focus alone; setting off raises nothing. Record the macOS version and
  the result with Mission Control "switch to a Space" off. Delete once checked.
- **Mobile agents web is unverified on a real phone (P212).** Covered by Go tests and Playwright
  WebKit/Chromium emulation only. Unchecked: the iOS soft keyboard with xterm (the compose row exists
  for it), the attach WebSocket surviving a backgrounded tab, and touch drag on a real device (tests
  drag with a mouse). IPv6 is not served. Delete once checked on a real iPhone and Android phone.
- **`lannet` is unverified on macOS (P223).** The route RIB default-route selection and the ARP
  table read (`NET_RT_FLAGS` with `RTF_LLINFO`, parsed with `route.ParseRIB`) are compile-checked
  only (`GOOS=darwin go vet`); Linux is covered by parser tests and a live check. Also unchecked:
  whether accepting LAN connections raises the macOS Local Network prompt. Delete once checked on a
  Mac.
- **Mobile traffic is plaintext on the LAN (P223).** Anyone on the same network can read what the phone
  shows and can copy the phone's cookie to act as it until it expires (30 days) or is revoked. Mitigated
  by the trusted-network gate, the warning and expiry; not removable without TLS, which the user
  declined. Delete only if TLS is adopted.
- **Claude Code redraw after a phone resize or reclaim is unobserved (P212 Part 2).** The PTY resizes
  to the phone's size on attach and back to the window's on return; the real `claude` suite does not attach a phone,
  so only the Go and e2e sides are checked. Delete once checked with an authenticated `claude` and a
  real phone.
- **Console reads on PostgreSQL and MySQL/MariaDB drain past the cap (P174).** At the cap `rows.Close()` discards the remaining rows off the wire: memory is bounded, server and network time are not. The Stop button ends a long drain. Delete once a driver offers a cheap server-side stop that keeps later statements in the batch intact.
- **Some Redis console commands are read whole before the cap (P174).** `SUNION`, `SINTER`, `SDIFF`, `EVAL`/`FCALL`, module commands and `GET` of a huge string have no bounded form; go-redis reads the reply whole, then the page is capped. Delete once those commands get bounded rewrites or a streaming reader.
- **Parts of an interactive `claude` turn are unobserved (P147, P149).** The real suite (`bun run test:claude`) launches the TUI, sees hooks including `Stop`, and drives `Send` into a session. Never seen against a real `claude`: the folder-trust prompt (the suite pre-trusts the folder), `claude --resume` of a stopped session, the initial ` -- ` message, send-then-archive completing after the turn, and a forwarded panel edit pasted into a `working` turn. Delete once checked on an authenticated desktop build.
- **Some reads of a later child's folder still ask.** A launch grants the folders of the children that exist then. For a later child Kira answers only an orchestrator's `Read` or `Grep` permission request. Still asked: `cat` or `ls` in Bash, any write, a grandchild's folder, an OpenCode session, a child on another host. A macOS sandbox fixes its read list at launch. An owner `ask` rule matching such a read is answered too; an owner `deny` still wins. Delete once a running session can be granted a new folder.
- **Weak mail receipts and a stale draft count.** An agent whose prompt event has no text (OpenCode), or an owner mailbox template without the ref, confirms mail by the next turn activity, which proves the turn ran, not that it read the paste. Word delete and history recall leave the typed-text count wrong, so mail waits until Enter or Ctrl-C. Delete once OpenCode reports prompt text and the count follows the input line.


- **A backgrounded `Bash` tool call cannot arm the `waiting` activity phase (agent-hooks rule, §4.8)**.
  `wakeArmed` is set only when a `PreToolUse`'s `toolName` is `Monitor` or `ScheduleWakeup`; `Bash`
  `tool_input` is never decoded (P86 privacy rule). A backgrounded watcher script shows as
  background work (`working`, P610), not `waiting`.

- **The background count can stick above 0 (P610)**. `background_tasks` is read only on `Stop` and
  `SubagentStop`. An interrupted subagent or a killed shell with no following turn leaves the last
  count in place, so the session keeps showing `working` until the next `Stop`, `SessionEnd` or
  `SessionStart`.

- **The ADE board's conflict pairs drop a rename/delete conflict whose two paths differ and
  neither lies in the pair's own shared-file set (`apps/kira-space/internal/ade/facts.go`)**. `pairFacts` intersects
  `git merge-tree --write-tree`'s conflicted paths against `shared` (each branch's own changed-path
  set) before reporting `conflicts`; a rename or delete on one side names a path the other side
  never touched, so the intersection is empty and the conflict is silently dropped from the pair's
  `conflicts` list even though `merge-tree` itself saw it. Closing this needs surfacing merge-tree's
  own conflicted paths outside the `shared` filter as a different signal (a follow-up phase's own
  call, since it changes the wire shape `pairs` promises).

- **A pending "Send to Claude, then archive" is held only by the open view (P148).**
  `follow_archive` (`kira-ade/src/plan/flow.rs`) is a task of the plan view that waits for the
  turns to end. Closing the window or quitting between the send and the turn's end drops the
  archive with no record, and the task stays unarchived with no further prompt. Closing this needs
  the pending archive persisted on the Go side.
- **The kept review resume point has no expiry.** `GitHost::save_review_session`
  (`kira-git-state/src/host.rs`) keeps it in the repo graph tab's state, unlike `gitreview`'s
  `IdleTTL` (14 days). An arbitrarily old branch and base choice is reapplied on the next mount.
  It is a small pointer, not review data, and goes away when the tab closes.
- **A linked worktree's own dirty state is read only on board load, an explicit `Refresh` and
  `ArchiveRisk` — never watched (P148).** A worktree a *person* or
  an agent dirties between two board loads (or between `ArchiveRisk`
  and the confirmed `ArchiveTask` that follows it) can still go stale for that window — no file
  watcher covers a linked worktree's own working tree the way `gitsession`'s existing repo watcher
  covers `.git` itself.


- **`apps/kira-space/internal/ipcfixture`'s fixture connection rows carry no MCP mode columns** (v1.7 M3). The committed `testdata/*.fixture.json` hold no `mcp_read_mode`/`mcp_write_mode`/`mcp_ddl_mode`, so each fixture connection logs "coercing connection row: unrecognised MCP ... mode". The `keyTypes` gap this item once named is fixed. Not rerun here for lack of Docker: whether the on-demand suite still diffs against the committed JSON is unconfirmed. Closing it needs the suite's own regeneration path (`KIRA_IPC_FIXTURES=write`) against the current schema.

- **Response bodies and gRPC response messages reach `kira.db` history unmasked**
  (F16, P108 Part 8). `apps/kira-space/internal/bridge/http.go`'s `maskSecrets` masks headers, redirect/final URLs and the
  rendered `Wire` exchange, but never `resp.Body` — `apps/kira-space/internal/httpclient/options.go`'s own
  `WireMask`/`wire.go`'s `capWireText` (P108 F12) mask the *request* body's wire text earlier, before
  truncation, but that is a different pass over a different field, and the response body stays
  untouched by either; `bridge/grpc.go`'s `maskGrpcResult` never masks `Messages[].JSON`.
  Accepted by design (P8 OQ-6, P11) — a request secret is masked because it's substituted from a
  known name/value pair; a response body is opaque server output with no such pairing to mask
  against. A server that echoes a secret back in its response body or a gRPC reply message
  therefore stores that secret in plaintext in history. Response headers, `Set-Cookie` included, are
  masked by `maskSecrets`. Closing this needs the same substituted-secret value set applied as a
  body/message scan.

- **`internal/mcphttp`'s HTTP server (both dbmcp and agentmcp) leaves `WriteTimeout`/`ReadTimeout` unset** (M7 finding
  #7 gave it `ReadHeaderTimeout`/`IdleTimeout` plus the cross-origin wrapper). Deliberate: the
  Streamable HTTP transport holds long-lived server-to-client streams, and a write/read deadline
  would cut one mid-response; a slow client body on a long POST is not a threat on loopback the way
  a slow header (`ReadHeaderTimeout`, now bounded) is. Loopback-only binding plus the cross-origin
  wrapper narrow who can reach the server further still, but a client that opens a connection and
  simply never finishes its response body can still tie one up indefinitely.

- **The SQL splitter does not track a Postgres `BEGIN ATOMIC … END` body** (F4, P108 Part 11). `lexOptionsFor` sets `compoundBlocks` only for SQLite and MySQL/MariaDB, so a Postgres `CREATE FUNCTION … BEGIN ATOMIC …; …; END` still splits at every inner `;`.

- **Op-log Re-run mis-splits a MySQL/MariaDB body with inner `;` and no `BEGIN`** (P636). The op log records a batch joined with `;\n` and no `DELIMITER`; Re-run re-splits it with `compoundBlocks`, which only follows `BEGIN`/`CASE` depth. `CREATE TRIGGER … FOR EACH ROW IF x THEN SET a = 1; END IF` splits at the inner `;`. Fix needs the Go op command to carry its own `DELIMITER` wrap.


**As of P100, every item from here through the comment-reload fan-out item below (including the
Performance: subsection) describes Kira Space, not Kira Studio** — the native code
workspace and git module both moved there in full, unchanged, so each limitation moved with the code
it describes. The items after it are Kira Studio's own (or, for the workflow-coverage item,
repo-wide).

- **The task Files window's tree does not follow the filesystem** (§7.1). It refreshes on window
  open, window focus and an explicit Refresh action only — a file created, deleted or modified outside the app
  is not reflected until one of those happens. There is no worktree watcher of any kind (P97 removed
  the only one this app ever had), so a live-refreshing tree needs one built for this purpose alone —
  a watcher's worth of complexity on a button.
- **The task Files window's search reads everything on disk.** There is no skip list, gitignore or
  include/exclude filter: `node_modules`, build output and `.git` text files are all searched, so a large
  tree is slower. The Stop button (`TaskFilesCancelSearch`) and the match caps bound a run; only binary
  file content is skipped (NUL in the first 8 KiB).
- **The task Files window's search results are a point-in-time snapshot with no live update.** A file
  changed, created or deleted after a search ran is not reflected until the search is re-run — the
  same posture the window's tree takes for its own listing.
- **The task Files window's search cannot match a pattern spanning multiple lines.** The scanner hands the matcher one
  line at a time (`^`/`$` anchor per line, D5); a `--multiline`-equivalent search is out of scope.
- **No standalone merge or rebase operation exists anywhere in this stack** (P67e §7). `op.run`'s
  `OpRequest` kinds have no such kind, `packages/git-ipc`'s contract has none, and the git crates
  have no merge or rebase dialog. Merge and rebase are reachable only as `remote.run`'s own pull
  strategies (`ff-only`/`merge`/`rebase`).
  P111 only added a `rebaseMerges` flag onto that existing pull path — still
  no standalone operation. Building one needs a new `OpRequest` kind, a new `opSpec`, a new preflight, a new dialog and a contract change — out of scope until a
  phase actually asks for it.

Performance:
- **One comment mutation with N open review diff tabs on the same branch triggers N+1 redundant
  `review.comment.list` re-anchoring passes** (a server-side cost) — C13-12 fixed the diff-reload
  fan-out (C14-2 fixed a regression in that same split) but not the comment-reload fan-out. Sent comments
  stay, so each pass grows longer over a session.

- **No light theme; `ade`'s kept tone and palette values are dark-only (P138)**. Kira Space has
  one dark `:root`; design §7 has no light palette. Kept tone text measures 1.6-2.4:1 on white
  (amber 1.79, red 2.40, green 1.78, blue 2.02, purple 2.11, grey 2.03) and work palette inks
  below 3:1 on white (`ade/v2/tones.ts`). All `ade` chrome resolves through `--kira-*`, so a light `:root` flips it with no
  `ade` edit. Closing this needs light tone variants plus a light `:root` in `packages/theme`,
  which changes kept values. Since P672 Part 7 only the plan board, task cards and the task step action outline (P692, same `--kira-status-*` values through theme `status-*` utilities) use the kept tones; every other `ade` surface uses theme tones.
  Step markers (`details/stepMarks.ts`) measure on the dark `#1b1b1e` ground: ok `#57bc8a` 7.34:1, warn `#d5b449` 8.55:1, info `#69a1e8` 6.43:1, error `#e66e68` 5.56:1, muted `#a1a1aa` 6.70:1. A future light theme must keep every marker at 3:1 or higher.

- **ClickHouse console: a `Nullable` string equal to `ᴺᵁᴸᴸ` renders as NULL (P168 Part 3).** The `*Strings` JSON format prints NULL as that text. The table read path settles it exactly with an `isNull(col)` flag; arbitrary console SQL has no safe place for one. Non-Nullable columns are exact. Delete if the console moves to a typed format.

- **Go and TS masks count Indic conjuncts differently (P168 Part 6).** `uniseg` v0.4.7 (latest) counts `क्ष` as 2 graphemes, ICU (Unicode 15.1, rule GB9c) as 1, so a Hindi name masks to a different bullet count in the grid preview than over MCP. The MCP render path (Go) is the boundary; the preview is advisory. No library fix exists.


- **Change request facts correct on the next request, not by push (P189).** No server-to-client change notification exists; a client revalidation after `refsChanged` can hit a stale server entry, bounded by the TTL and the next refs change.
- **The graph keeps its pre-refresh scroll offset after an auto refresh (P203).** A new tip is off screen until scrolled or remounted.
- **Docker: remote `tcp://` without TLS is allowed (P200),** flagged `secure: false` in the UI. Exec sessions stay in the Terminal tab's chip list after the container stops; close the chip by hand.
- **Docker restore: the bridge-ID boot marker is unverified on Docker Desktop, Colima and OrbStack (P334).** Measured on Linux dockerd only. Check on a Mac: restart the VM with containers running, open Docker, expect the banner. Delete once confirmed.
- **Docker restore: engines without a default bridge network (P334)** detect a restart only when this session saw the outage. No launch-time detection.
- **Docker restore: a restart while Kira Studio was closed, then a deliberate CLI stop, is offered for restore (P334).** Indistinguishable from a casualty. Click-only, so harmless.
- **The phone sees desktop worktree paths (P231 B-4).** Board `branches[].worktree` is a local path served to paired phones. Open user decision; delete once decided.
- **Dock Quit, logout and shutdown drop unsaved file edits without asking (P419).** Cmd+Q, menu Quit, window and tab close and an updater restart ask. A tab (1000 ms) or mode (150 ms) save still in its quiet moment is lost there too. Intended by the owner.
- **A user-exported `CLAUDE_CODE_AUTO_COMPACT_WINDOW` overrides a step's auto compact limit (P431).** Claude Code reads the env var before `--autocompact`, and Kira passes its environment through, so the step setting has no effect while the variable is set.
- **Capture popup focus and the hotkey are unverified on a real macOS, Windows or Wayland desktop (P430, P870).** Tests drive a fake shortcut manager and a fake window manager. Chord registration, the popup taking keyboard focus (`CaptureService.Ready` runs `FocusWindow`; macOS panel stays non-activating) and the Wayland portal prompt need a manual run: press the hotkey with another app frontmost and type at once; keys must land in the title, Esc must return focus to the previous app.
- **The Wayland state stays `requested` (P430).** The portal does not report the trigger the user bound, so Kira cannot confirm it works.
- **Capture reads clipboard text only (P430).** Images and files on the clipboard show the empty state.
- **No retention for task-linked data (P543, P544).** Tasks are archived, never deleted, so the `ade_tasks` cascades never fire. Proofs linked to a task (`pruneClosed` skips them) keep their payloads, and `ade_db_audit` keeps up to 2000 rows per task, forever. A retention rule for archived tasks is not decided.
- **Review-class licences are baselined, not accepted (P838).** `lint:licenses` ratchets 10 packages under MPL-2.0, EPL-2.0, LGPL, OFL-1.1 or CC-BY (Go `go-sql-driver/mysql`; JS `lightningcss` (3), `elkjs`, sharp-libvips, fonts (2), `@vscode/codicons`, `spdx-exceptions`). `NOTICES.md` covers mysql, elkjs and the fonts, and codicons are credited already; build-time ones need none. The 160 `direct` entries were seeded `baseline`, never reviewed for community-edition or gated features.
- **Darwin cgo files are not analysed by `audit:go` and `lint:dead:go` on Linux (P838).** The darwin pass runs `GOOS=darwin -tags purego` without cgo, so `darwin && cgo` files (keychain, metrics, localauth, imageclip, datagrip, fswatch backends) stay out. A function dead only because its sole caller is such a file is not found; a vulnerability reached only from one is not reported. Delete once a macOS CI run covers them.
- **Flake and perf follow-ups from v0.3.34 (P867, P868, P871).** Open for v0.3.35: (1) `dbmcpflow TestExecTool/selectTail` fails once under load on the 2 s `selectTimeout` const in `internal/execcmd/selectq.go`; needs a test seam. (2) 46 raised `test.setTimeout` calls; time each spec idle, split any test over 60 s. (3) Sortable `toPass` nudges (`script-order.spec.ts`, `automationsLifecycle.ts`) need a grid render-settled hook and a drag-registered signal. (4) Mobile `waitForQuestion` `toPass` blocks. (5) Review snapshot `markMany` for 1,506 files takes 697 ms against 600 ms; try `prepareMark` on an errgroup. (6) Add popover: Enter needs one ArrowDown to highlight the intake row. (7) `repos8/warm` candidate listing takes 8.9 ms against the 2 ms estimate.
- **Unattached worktrees and the push baseline live in memory (P907).** A restart drops the candidates of an unattached worktree and records no push event for a push made while Kira was down; pushed state still shows from git.
- **No task-wide substep cap (v0.3.36).** A step holds at most 20 substeps and a list at most 50 steps, so the step block in `state` answers, handovers, `state.yaml` and the compact reminder can reach 1000 lines plus the total. Agent-written lists are small; add a cap if a real task grows past it.
- **A TUI step finish reaches the orchestrator at the next stop.** The forward waits for the stop so the handover draft exists; a session that finishes and never stops again, or a Kira restart between the two, sends nothing. The orchestrator still sees the finish on the rail.
- **Effort is refused for opencode agents (v0.3.36).** `agent.spawn` with `effort` on opencode answers an error: the opencode TUI has no effort flag (only `opencode run --variant` does). Delete once the TUI takes one.
- **The orchestrator restart counter lives in memory (v0.3.36).** A Kira restart resets it to 0, so a crash loop across restarts can exceed 3 restarts in total.
- **A PR already open when Kira first observes a task branch gets no `pr.open` (P912).** The first observation is the baseline. The timeline gap and cap counts live in memory and reset on restart.
- **`exec` and Kira's own tools run outside the task sandbox (v0.3.40).** A task whose network is `off` or an allowlist still reaches any host through `exec git` (fetch, pull, push, clone), `exec curl`, `gh` and unknown commands, since the owner's `execUnknown` default is allow and exec git is on for every task session. The sandbox popover and the phone facts say so; nothing enforces it. Closing it means resolving exec network verbs against the task's host list, a decision for the owner.
- **Preview of a literal prompt with template text errors.** `dbmcp.instructions` is a literal entry whose text holds `{{plain.name}}`; `renderPartsWith` in `internal/llmprompts/parts.go` parses it before checking `e.literal`, so the preview fails with `function "plain" not defined`. Check `e.literal` first, as `render.go` does.
- **A worktree the agent creates in the sandbox can point git at another config, and the pointer rules are unverified on a Mac.** The profile denies rewrite and create (not unlink, so `git worktree remove` works) on the pointer files that exist when a run starts (`Policy.GitProtect`), and unlink (Seatbelt's rename source) on the common dir and its `worktrees` folder. A worktree created during the run has no deny, and its own admin dir `<common>/worktrees/<name>` can be renamed aside, since removing it is the same operation. Kira's git is covered: every `RepoEntry` spawn pins `GIT_COMMON_DIR`, and reconcile adopts a worktree only when its `.git` is a plain file naming a real dir under `<common>/worktrees` (`worktreePointerSound`). A swapped admin dir still feeds git its private files (`HEAD`, `index`, and `config.worktree` where `extensions.worktreeConfig` is on). Only the user's own git stays uncovered. Unverified on a Mac: the split of `file-write-data`/`file-write-create` from `file-write-unlink`, that `git worktree remove` of a launch-time worktree passes, and that moving `<common>` or `<common>/worktrees` aside fails; check `TestEnforceGitPointers` and Mac checklist step 14, then drop the unverified part.
- **GPUI test host: an unmarked one-character label can go unseen (P970).** `width_probe` in `kira-testhost/src/shaped.rs`
  accepts a lone character that any recorded line holds: GPUI's line wrapper measures characters through the same
  `layout_line` call, once per font and size, and the text system gets no flag telling a measurement from a label.
- **The upgrade hold covers only connections Kira had already loaded (v0.4.6).** A restricted file first seen
  after the upgrade (a new device, or one synced from an older version) keeps the query modes it says
  (`connfiles/upgrade.go`). Delete at v0.5.0.
- **`main` has never saved the Linux `release` Rust set (v0.4.7).** The warm failed on its first run; `dev` is on
  `main`, saved by the Pages run. Check: `warm rust release` passes on `main`, then the next PR's first run logs
  `Cache hit for: rust-target-Linux-…-release-` in `app-stage (Linux)`. Delete then.
- **The Go cache trim has not deleted a real entry (v0.4.9).** `scripts/trim-go-caches.sh` deletes only on `main`;
  branch runs dry-run. Check: once an OS holds a third entry, the `trim-go-caches` job on `main` deletes the oldest
  with no warning. Delete then.
- **A PR does not compile optimised macOS code (v0.4.7).** `app (macOS)` builds with the unoptimised `ci` profile. An
  error that shows only when macOS-only code is optimised appears first in `release.yml`, after the merge.
- **`state.yaml` can lag the host on a repo without a change request index (P997).** A stale cache refreshes in the
  background after the watcher pass, so the file trails by one pass (5 min). After a restart such a repo's row has no `pr`
  until the first pass. GitHub and Azure both have an index once the first load ends.
- **`task.yaml` copies on a host that never starts stay (v0.4.9).** `ade/taskyamlcleanup.go` deletes them at start and
  skips a stopped host. Delete at v0.5.0.
- **A file upload given up halfway leaves a `.d` temp file in the listing (P1025).** The runner discards an unfinished
  chunked write only when its link closes, and a link holds at most 16. The Go client does the same.
