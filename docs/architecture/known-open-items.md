# Known open items

Known open items: real, currently-true limitations, one list.

## Known open items

- **GPUI: two crates are vendored (P959).** `apps/kira-space-gpui/vendor/gpui-component` and `vendor/gpui-base` are 1.1.0 plus the patches listed in each `KIRA-PATCH.md`, wired by `[patch.crates-io]`. Drop a copy when a release covers its changes.
- **GPUI seam: four big results in flight delay small calls past 2 ms (P958).** With four 1 MiB file reads in flight on a 4-core Linux box, an empty call's p95 is 5.6 to 6.1 ms (p50 1.0 ms); with one it is 0.7 ms, idle 0.4 ms. The cost is per result, spread over Go (producing and encoding it) and Rust (decoding it); the four cores are busy. The latency test asserts one in flight and only prints four (`crates/kira-backend/tests/sidecar/latency.rs`, `--nocapture`), so a regression with four fails nothing. The limit for four is undecided.
- **GPUI: a 5 MB diff holds about 430 MiB (P971).** `bench-gpui.sh` `diff-split` and `diff-unified` RSS 427 to 432 MiB on Linux (limit 850), about 225 MiB over `editor-small` (204 MiB). About 207 MiB of that is live heap: the lines and highlight spans in the vendored `gpui-component` `DiffState`; narrowing them is not done. macOS releases no freed heap and is unmeasured. `editor-large` on 5 MB held 444 MiB when last measured (P965 Part 1).
- **GPUI: the response-formatting indicator has no passing UI spec (P965 Part 1).** `ui-leftovers.spec.ts` "response formatting is hidden at 100 ms and visible within 1 s" stays pending: the test host runs background work inside the click, so the pending state is never on screen, and the debug editor then wraps the 800,000 lines past the host's 120-frame limit.
- **A transformed environment secret is not masked in a bound script (P862).** The masker matches the secret value verbatim; a script that base64-encodes or splits it prints it unmasked in the run log.
- **A grid submenu overlaps its parent on WebKit (web app).** `studio/grid-copy-menu.spec.ts` ("right-click copy
  matches the keyboard per selection kind") measures 5 px against a bound of 4 on the `ui` project. Goes with the web
  app (P966).
- **Two suites have no CI job.** `test:e2e-real` and the complete flow suite (`test:flows:complete`, `KIRA_FLOW_COMPLETE`) run only by hand. PR CI runs `go-containers` and the `test-matrix` complete adapter matrix (`KIRA_TEST_MATRIX`).
- **A long exec run cannot be stopped from the phone (P776).** Stop lives in the desktop Operations panel and status bar; mobileweb has no ops panel. The time caps still end the run.
- **`ade_tasks.color` CHECK still allows 0-19 (P764).** The store holds 10 slots; Go guards the patch and create paths. Tighten to `BETWEEN 0 AND 9` the next time `ade_tasks` is rebuilt. A direct write of 10-19 would paint as slot modulo 10.
- **Tab drag-out is off on Linux Wayland (P722).** No global window position exists; the tab menu moves tabs there.
- **Cross-window tab drop is unverified on real macOS, Windows and Linux X11 (P722).** Manual checklist in the P722 plan.
- **A truncated hold loses output (P722).** Over 1 MiB produced while a terminal moves drops the middle; the target shows a notice.
- **Overlapping windows resolve to the most recently focused (P722).** No z-order API exists.

- **An outside-editor save is credited to the live agent (P703).** With one live Space grant on a task the watcher cannot tell the agent's save from the user's own editor save. The save lands as that agent's write (`accepted_by`, handover `source`). With no live agent the save is not applied.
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
- **No out-of-process crash harness (v0.3.13).** `flowharness.Snapshot`/`CrashTo` model lost post-snapshot writes and WAL recovery only, not a torn single-file write or a mid-operation kill. A true SIGKILL test needs the composition root in a subprocess.
- **A fetched but not integrated remote branch shows no state beyond ahead/behind (v0.3.13).**
- **`wget <url>` in the API import dialog parses as URL `wget` (v0.3.13).** It gets a `multiple-urls` warning; only the paste path checks `looksLikeCurlCommand`.
- **Review marks stay `full` after a content change (v0.3.13).** The file carries `changedSinceReview` instead of resetting to unreviewed.
- **ADE SQLite reads queue behind writes (P622).** `internal/sqlitex` opens one connection (`SetMaxOpenConns(1)`), shared with Kira Studio, so every read waits for any write in flight. A read pool needs a read-after-write audit of every repo method and a rollback switch. P622 cut the reads and writes that queued most (board snapshot, deferred marks, log trim, runs index). Delete once a read pool ships.
- **Board history rides the board wire (P622).** `adewire.Board.History` ships every archived task with each board read. The frontend reads it only through `useBoardHistory` (`ade/v2/readQueries.ts`), so a lazy query of its own is a contained follow-up (backend and frontend together). Delete once history has its own query.
- **A state switch or rename holds `taskMu` across a git read (P623, P775).** `followRow` takes the row's task lock, then reads `BranchInventory` under it. No path holds the task lock across a git write or a network call. The read also takes `repoMutex` (`lockedInventory`; order task lock then repo lock). Delete once the inventory read moves out of the lock with a re-check.
- **`TestDbMcpBrowsePreferredThroughClaude` is flaky (P623).** Real-claude suite: the model sometimes calls `run_query` instead of `browse_table`; it also fails on the pre-chapter base. Fix is tuning the Studio DB tool descriptions. Delete once the test is stable.
- **Config sync repos.** Deactivation is per shared unit, not per target repo. A local `environments` list loses its comments on a combined write. An origin change on a registered repo is seen at the next refresh, not live.
- **Config sync validators.** `connections`, `api`, `runs` and `workflows` get the generic gate (YAML parse, credential scan) on shared files; their decoders are package-private, so a malformed file that parses as YAML reaches disk and the module's loader flags it on reload. Agent, steps and prompts validate with their own decoders.

Kept only while genuinely open — delete an item the moment it's resolved, never mark it done in
place. `docs/WORKING_AGREEMENT.md` states the process rule; this is the list itself.


- Table allow list (P532) cannot see: postgres console `SET search_path`; triggers, rules, FK cascades and view definitions that run server-side; user-defined operators; regclass-literal built-ins such as `nextval`; mysql loadable UDFs. ClickHouse and MariaDB syntax the parser lacks is refused, so such statements cannot run under a list.
- Masked browse (P535): a filter value containing `;` fails the statement classifier and is refused while the plan check is on. An unfiltered browse of a table past the row threshold is refused as expensive, as `run_query` is. Masking matches by column name, as everywhere. Paging is offset only, to offset 100000. ClickHouse and tables with no primary or unique NOT NULL key page without a stable order (`stableOrder` false). With no requested order, or ties, the relational adapters' own tiebreaker sorts by the primary key even when it is masked, so row order reveals the masked key's order.
- Column review (P534) checks at most every 30 s. A run_query result column that is no column of the statement's relations in the last check (an alias, or a column another client added) forces one live read of those relations' containers; names that stay unmatched are remembered per statement until the next full check. A statement whose relations cannot be named falls back to a name-only match against every relation, so a column another client adds under a name already in use elsewhere can reach the agent until the 30 s recheck. Withholding matches by name, so a renamed column counts as new and a reviewed column also withholds a new one of the same name. Scripts, ops and views over unreviewed columns are not checked. Closing the window fully needs result-column provenance from each driver.
- **External approval origin names the MCP client only (P520).** The origin line shows the client name for external clients; session steps carry their own identity (P548). The working directory is not sent, so it cannot be shown or verified. Delete once the CLI reports it.
- **Audit trail covers session servers only (P547).** The external `kira-studio` server and ad hoc sessions without a task record nothing. Delete once external clients carry a task identity.
- **Mermaid syntax is checked only in the proof window (P541, P794).** Go checks each fence header and the safety rules, not the grammar. The agent learns of a parse error only if the user reports it. Image nodes (`@{ img: ... }`) are accepted and stored but not drawn: the window shows "Loading error." and the source.

- **A branch rename (followed from git, or UI) does not migrate `review_session` rows or stored artifact URLs (P517).** They keep the old branch name; orphaned review sessions clear at the next review start. Delete once rename rewrites both.

- **Removed review lines miss oversized deltas (P499).** A reviewed file whose snapshot-to-current patch exceeds `MaxPatchBytes` has no parsed hunks, so no removed lines are captured for it. Delete once capture diffs without the patch cap.
- **WebKit WebContent PSS grows after leaving and returning to ADE (P480, P481, P693).** The retained ADE tree is fixed on Chromium: after P693 the shell is collected on leave (`ade-v2-retention`), Vue instances at `left` are 409 (ade20), 374 (ade-idle), heap `back` - `board` is +0.9 MB (ade-idle) and PSS -5.5 MB. WebKit `back` - `board` stays +33.4 MB (ade-idle, was +51.3) and +70.8 MB (ade20, was +78.0, +45.9 over the `task` checkpoint); the probe cannot force a GC on WebKit, so retained tree and unreturned JSC/bmalloc pages are not separable. Delete once a WebKit GC hook or a Mac `footprint` run shows `back` - `board` at or under 10 MB, or shows the growth is allocator slack.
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
- **Multi-image clipboard is unverified on a real Mac (P621).** The `imageclip` cgo shim and its darwin test (`TestWriteImagesPrivatePasteboard`) have not run on macOS; PR CI `checks (macOS)` compiles the shim and runs its `go test -tags imagecliptest` line. Check: `DEV_ENVIRONMENT.md` Mac checklist steps 11 and 12. Delete once the test passes in PR CI and the steps pass on a Mac.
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

- **Quit discards staged grid edits and dirty edit buffers (P267).** Tab close and dialogs guard unsaved edits; app quit does not. Accepted by the user (P266 decision).
- **Backend and git-core text is English-only (P265).** Accepted by the user. Go errors outside the catalog and `packages/git-core` strings stay English.
- **Claude Code usage limits show only what Kira-started sessions report (P239).** Claude Code sends
  `rate_limits` only for claude.ai Pro and Max plans and only after the first API response of a
  session, so the item reads `Usage: –` until then. A session in another terminal is invisible.
  Unverified on a real Mac build and on Team or Enterprise seats.

- **Desktop notifications are unverified on macOS (P238, P246).** Covers agent notes in Space and
  prompt notifications in both apps. Needs a signed bundle and the user's
  one-time OS permission; a dev build run outside a bundle cannot post (Wails checks the bundle id).
  The darwin sink compiles only with cgo on a Mac. Linux and `-tags server` builds post nothing.
  Delete once checked on a signed Mac build.
- **Approval focus is unverified on macOS (P338).** Compiled and flow-tested with a fake window
  seam only; `internal/shell/unhide_darwin.go` needs cgo on a Mac to compile. Wails calls
  `activateIgnoringOtherApps:`, deprecated since macOS 14. Checks on a signed build, with a write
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
- **Parts of an interactive `claude` turn are unobserved (P147, P149).** The real suite (`bun run test:claude`) launches the TUI, sees hooks including `Stop`, and drives `Send` into a session. Never seen against a real `claude`: the folder-trust prompt (the suite pre-trusts the folder), `claude --resume` of a stopped session, the initial ` -- ` message, send-then-archive completing after the turn, and a paste into a `working` turn (a forwarded panel edit or mail). Delete once checked on an authenticated desktop build.
- **Native close/hide wiring of review windows is unobserved (P150).** A server build has no native window; `closeDecision` has a test, the Wails hooks do not. The P354 main-thread unhide fix on a second Review code press is covered by an ordering test only; the AppKit abort itself is unobserved. Delete once checked on a desktop build.
- **Tab switch remounts above the 50 ms product budget in the WebKit sandbox (P139 Part 2)**. Every
  switch remounts `DataView` and SlickGrid, no tab caching. The sandbox measures p95 159-363 ms and
  gates at 300 ms (`budgets.spec.ts`); ~47 ms of it is Vue component work, and Tailwind v4's
  `@property` fallback, live only on WebKit builds without `margin-trim`, doubles every restyle.
  Real WKWebView is unmeasured. Delete once the Mac check in `docs/PERF.md` §3 settles it.

- **Documents list: the fastest wheel flick still misses 50 ms frames (P161)**. A flick jumps the
  window past every rendered row each frame, so each frame mounts a whole new window of 160 px
  expanded rows (head, badges, tree lines). After P161's shared row tooltip and px overscan, the WebKit
  sandbox measures flick frame p95 62-72 ms, 26-56 of 80 frames over 50 ms (before: p95 157-177, 78-82
  over). Further cut needs lighter rows while scrolling (`isScrolling` placeholders), which changes
  what is drawn: user call. Delete once decided and measured.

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

- **A linked worktree's own dirty state is read only on board load, an explicit `Refresh` and
  `ArchiveRisk` — never watched (P148).** A worktree a *person* or
  an agent dirties between two board loads (or between `ArchiveRisk`
  and the confirmed `ArchiveTask` that follows it) can still go stale for that window — no file
  watcher covers a linked worktree's own working tree the way `gitsession`'s existing repo watcher
  covers `.git` itself.

- **A pending "Send to Claude, then archive" lives in the renderer, not persisted (P148)**. The v2 `adeDialogs` store's in-flight bookkeeping (`archive:<task>`) is a plain reactive `Map`, gone on
  reload or window close; a reload or close between the Send and the agent's own `Stop` drops the
  pending archive with no record it was ever requested, and the branch stays unarchived with no
  further prompt. Closing this needs the pending archive itself surviving a reload (a persisted
  Go-side flag on the task), a later phase's call.

- **`apps/kira-space/internal/ipcfixture`'s fixture connection rows carry no MCP mode columns** (v1.7 M3). The committed `testdata/*.fixture.json` hold no `mcp_read_mode`/`mcp_write_mode`/`mcp_ddl_mode`, so each fixture connection logs "coercing connection row: unrecognised MCP ... mode". The `keyTypes` gap this item once named is fixed. Not rerun here for lack of Docker: whether the on-demand suite still diffs against the committed JSON is unconfirmed. Closing it needs the suite's own regeneration path (`KIRA_IPC_FIXTURES=write`) against the current schema.

- **`maskedColumnRenamedOrHidden`'s outer-statement scan can't see into a pre-existing view
  definition** (M7 round 2, finding #1). A view that itself renames a masked column
  (`CREATE VIEW v AS SELECT email AS e FROM customers; SELECT e FROM v`) mentions the masked
  column's real name nowhere in the statement `run_query` actually sees, so the
  refusal that catches an inline alias (`SELECT email AS e FROM customers`) can't fire here — `e`
  renders unmasked. Closing this needs the view's own definition visible to the scanner (a
  per-adapter catalog lookup resolving a view name back to its defining query), out of proportion
  to a text-scanning heuristic that deliberately does no real SQL parsing elsewhere either.

- **M5's correlation tag doesn't verify a masked value's provenance** (M6 round 1, architecture/
  functional-correctness findings). The tag lets an AI client tell two masked cells apart or match
  them (same real value → same tag) without seeing the real value — but it's computed from whatever
  text lands in a result column matching a masked column's name, with no check that the value
  actually came from a real table row. A query like `SELECT 'Maria Gonzalez' AS name` gets tagged
  the same as a real row holding that name, so a client that deliberately probes with guessed values
  can build a tag-to-value lookup table. **Accepted, not a defect to fix**: this app's threat model
  for masking is accidental exposure to an AI client, not an adversarial client trying to exfiltrate
  data on purpose — by explicit decision. Fixing it for real would need per-adapter SQL parsing to
  confirm a column is a genuine table reference rather than a literal/expression, which is out of
  proportion to a threat this app doesn't defend against. Noted here so a future review doesn't
  re-flag it as new.

- **A legitimate JSON/array column is over-refused on a masked connection** (F1, P108 Part 7).
  `renderPage`'s fail-closed rule refuses any `TabularPage` column whose `TypeClass` is JSON or
  Other on a masked connection outright, with no attempt to tell a genuinely unrelated JSON/array
  column apart from one carrying a masked value through `row_to_json`/`json_agg`/a whole-row
  composite. The stronger fix — resolving an output column back to its real source column via
  Postgres's own `FieldDescription.TableOID`/`TableAttributeNumber` provenance — was declined as out
  of proportion to this finding: it would span the adapter's `OpCtx`/statement-execution path and
  `render.go`'s matching logic, a materially larger structural change than the finding itself.
  Closing this needs that provenance wiring.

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

- **First-launch window-size clamp (P22 D6(a)) still can't apply to the very first window a fresh
  install opens** (round-2 review finding 4). Repo-root `internal/shell/openwindow.go`'s
  `OpenWindow` now resolves `app.Screen.GetPrimary()` fresh per call rather than once before
  `app.Run()`, which lets `DefaultBounds` (`internal/shell/window.go`) see a real work area for a
  window opened well after `Run()` (Dock-reopen minting a fresh window, "New Window" with nothing to
  cascade from). But every window opened at startup is still built before `app.Run()` even runs
  (`main.go`'s own top comment), and on macOS the
  screen cache isn't populated until `ApplicationDidFinishLaunching` fires, strictly after `Run()`
  is called. So a genuinely first-ever launch still gets the unclamped 1280×800 default until the
  window is resized once. Fixing this needs deferring startup window creation until after that
  event fires — a materially larger structural change than this fix.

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
- **`.vue`/`.svelte` files color as plain HTML in C5's Monaco viewer** (§9.4). No Monaco grammar
  exists for either, so a `<script>` block's contents color as HTML text, not as TypeScript/
  JavaScript — the alternative is a hand-written SFC Monarch grammar, which
  `docs/WORKING_AGREEMENT.md`'s library-reuse-first rule declines.
- **The task Files window's search reads everything on disk.** There is no skip list, gitignore or
  include/exclude filter: `node_modules`, build output and `.git` text files are all searched, so a large
  tree is slower. The Stop button (`TaskFilesCancelSearch`) and the match caps bound a run; only binary
  file content is skipped (NUL in the first 8 KiB).
- **The task Files window's search results are a point-in-time snapshot with no live update.** A file
  changed, created or deleted after a search ran is not reflected until the search is re-run — the
  same posture the window's tree takes for its own listing.
- **The task Files window's search cannot match a pattern spanning multiple lines.** The scanner hands the matcher one
  line at a time (`^`/`$` anchor per line, D5); a `--multiline`-equivalent search is out of scope.
- **Native `review.session.save`/`.load` (`repo/git/reviewSession.ts`, backed by the pinned
  repo-graph tab's own persisted state) has no expiry**, unlike `gitreview`'s own `IdleTTL` reaper window. A native resume point can
  be arbitrarily old and still gets silently reapplied on the next cold mount — no fix
  attempted here, since the pinned tab's state is small (a branch/mode pointer, not the review data
  itself) and already goes away when the tab or workspace closes.
- **No standalone merge or rebase operation exists anywhere in this stack** (P67e §7). `op.run`'s
  `OpRequest` kinds have no such kind, `packages/git-ipc`'s contract has none, and `packages/git-ui`
  has no `MergeDialog`/`RebaseDialog`. Merge and rebase are reachable only as `remote.run`'s own pull
  strategies (`ff-only`/`merge`/`rebase`).
  P111 only added a `rebaseMerges` flag onto that existing pull path — still
  no standalone operation. Building one needs a new `OpRequest` kind, a new `opSpec`, a new preflight, a new dialog and a contract change — out of scope until a
  phase actually asks for it.

Performance:
- **One comment mutation with N open review diff tabs on the same branch triggers N+1 redundant
  `review.comment.list` re-anchoring passes** (a server-side cost) — C13-12 fixed the diff-reload
  fan-out (C14-2 fixed a regression in that same split) but not the comment-reload fan-out.

- **No light theme; `ade`'s kept tone and palette values are dark-only (P138)**. Kira Space has
  one dark `:root`; design §7 has no light palette. Kept tone text measures 1.6-2.4:1 on white
  (amber 1.79, red 2.40, green 1.78, blue 2.02, purple 2.11, grey 2.03) and work palette inks
  below 3:1 on white (`ade/v2/tones.ts`, `palette.ts`). All `ade` chrome resolves through `--kira-*`, so a light `:root` flips it with no
  `ade` edit. Closing this needs light tone variants plus a light `:root` in `packages/theme`,
  which changes kept values. Since P672 Part 7 only the plan board, task cards and the task step action outline (P692, same `--kira-status-*` values through theme `status-*` utilities) use the kept tones; every other `ade` surface uses theme tones.
  Step markers (`details/stepMarks.ts`) measure on the dark `#1b1b1e` ground: ok `#57bc8a` 7.34:1, warn `#d5b449` 8.55:1, info `#69a1e8` 6.43:1, error `#e66e68` 5.56:1, muted `#a1a1aa` 6.70:1. A future light theme must keep every marker at 3:1 or higher.

- **ClickHouse console: a `Nullable` string equal to `ᴺᵁᴸᴸ` renders as NULL (P168 Part 3).** The `*Strings` JSON format prints NULL as that text. The table read path settles it exactly with an `isNull(col)` flag; arbitrary console SQL has no safe place for one. Non-Nullable columns are exact. Delete if the console moves to a typed format.

- **Go and TS masks count Indic conjuncts differently (P168 Part 6).** `uniseg` v0.4.7 (latest) counts `क्ष` as 2 graphemes, ICU (Unicode 15.1, rule GB9c) as 1, so a Hindi name masks to a different bullet count in the grid preview than over MCP. The MCP render path (Go) is the boundary; the preview is advisory. No library fix exists.

- **A pending insert row's cell is a single-line `<input>` (P176).** A staged value with a line break (pasted TSV/CSV) shows flattened, and typing in that input restages it without the break. Delete once insert cells move to the inline cell editor's textarea.

- **Change request facts correct on the next request, not by push (P189).** No server-to-client change notification exists; a client revalidation after `refsChanged` can hit a stale server entry, bounded by the TTL and the next refs change.
- **The graph keeps its pre-refresh scroll offset after an auto refresh (P203).** A new tip is off screen until scrolled or remounted.
- **`ui-timing` budgets fail in the WebKit sandbox even on an idle host (P250, P264, P266, P267, P277, P443).** Two Studio tests fail (`budgets.spec.ts` interactions, `perf.spec.ts` scroll); the rest of `ui-timing` passes. Measured idle (load below 2, no leftover process): scroll work p50 17-18 ms vs 16, `perf.spec.ts` scroll frame p95 89-96 ms vs 80, tab switch p95 up to 363 ms vs 300, cached tree expand p95 58 ms vs 50, console keystroke p50 55 ms vs 50. Cause: this host's WebKit runs JS work 1.8x and DOM work 2.9x slower than Chromium on the same host. The same code passes in Chromium with margin. Profiling found no hot-path work left to cut (SlickGrid render, keystroke and tree paths are already batched), so no `perf` change landed. Budgets are never loosened. P443 (2026-11-01): the same failure showed on base `6ba267359` (Playwright 1.63) at keystroke p50 53-56 ms; on Playwright 1.64.1 with an idle start (load 0.68 and 0.97) all four tests passed twice: keystroke p50 39.0 ms in the Before run, 36.0 ms in `bun run test:ui:timing` (budget 50 ms, unchanged). Two passes do not clear the item; the drift from the P139 32-36 ms and the pass/fail swing between runs stay unexplained. `ui-timing` left `bun run test:ui`; CI still runs it. Delete once the project passes on the CI runner, a Mac or a faster host.
- **Docker: remote `tcp://` without TLS is allowed (P200),** flagged `secure: false` in the UI. Exec sessions stay in the Terminal tab's chip list after the container stops; close the chip by hand.
- **Docker restore: the bridge-ID boot marker is unverified on Docker Desktop, Colima and OrbStack (P334).** Measured on Linux dockerd only. Check on a Mac: restart the VM with containers running, open Docker, expect the banner. Delete once confirmed.
- **Docker restore: engines without a default bridge network (P334)** detect a restart only when this session saw the outage. No launch-time detection.
- **Docker restore: a restart while Kira Studio was closed, then a deliberate CLI stop, is offered for restore (P334).** Indistinguishable from a casualty. Click-only, so harmless.
- **Visual baselines are recorded in the dev sandbox (P227, P229, P242, P245, P247, P264, P266).** Accepted by the user. 13 Studio, 4 Space Settings and 3 git-module PNGs; the suites pass there. CI render may drift (0.6-1% on 13 specs before the P264 re-record); if the CI job disagrees, regenerate there and check each diff is the expected change only.
- **The phone sees desktop worktree paths (P231 B-4).** Board `branches[].worktree` is a local path served to paired phones. Open user decision; delete once decided.
- **Space repo-graph specs time out on first paint under heavy load (P230, P231, P243, P277).** Under 8 busy loops with `--repeat-each=40 --workers=8` (recipe in `docs/DEV_ENVIRONMENT.md`) app boot to graph row 0 takes 5-11 s against a 5 s default wait, 1.3 s idle. Failures: `repo-graph-refresh` scroll test 8+ of 40, `repo-graph-paging` 9 of 48 (`graph-svg` wait in `openRepo`), `repo-graph-columns` 3 of 400, `repo-workspace` 4 of 252. All pass idle (`test:ui`: 576 passed). Cause: CPU starvation of the whole app boot, not a test step. Delete once the boot is cheaper or the machine faster.
- **Quitting Kira Space with an unsaved file edit discards it without asking (P419).** The quit confirm is computed in Go from agents, runs and scripts and has no renderer state. Closing the last window only hides it, so the draft survives that path.
- **A user-exported `CLAUDE_CODE_AUTO_COMPACT_WINDOW` overrides a step's auto compact limit (P431).** Claude Code reads the env var before `--autocompact`, and Kira passes its environment through, so the step setting has no effect while the variable is set.
- **Capture popup focus and the hotkey are unverified on a real macOS, Windows or Wayland desktop (P430, P870).** Tests drive a fake shortcut manager and a fake window manager. Chord registration, the popup taking keyboard focus (`CaptureService.Ready` runs `FocusWindow`; macOS panel stays non-activating, a webview that is not first responder would need a `makeFirstResponder:` shim in `internal/shell`) and the Wayland portal prompt need a manual run: press the hotkey with another app frontmost and type at once; keys must land in the title, Esc must return focus to the previous app.
- **The Wayland state stays `requested` (P430).** The portal does not report the trigger the user bound, so Kira cannot confirm it works.
- **Capture reads clipboard text only (P430).** Images and files on the clipboard show the empty state.
- **No retention for task-linked data (P543, P544).** Tasks are archived, never deleted, so the `ade_tasks` cascades never fire. Proofs linked to a task (`pruneClosed` skips them) keep their payloads, and `ade_db_audit` keeps up to 2000 rows per task, forever. A retention rule for archived tasks is not decided.
- **Review-class licences are baselined, not accepted (P838).** `lint:licenses` ratchets 10 packages under MPL-2.0, EPL-2.0, LGPL, OFL-1.1 or CC-BY (Go `go-sql-driver/mysql`; JS `lightningcss` (3), `elkjs`, sharp-libvips, fonts (2), `@vscode/codicons`, `spdx-exceptions`). `NOTICES.md` covers mysql, elkjs and the fonts, and codicons are credited already; build-time ones need none. The 160 `direct` entries were seeded `baseline`, never reviewed for community-edition or gated features.
- **Darwin cgo files are not analysed by `audit:go` and `lint:dead:go` on Linux (P838).** The darwin pass runs `GOOS=darwin -tags purego` without cgo, so `darwin && cgo` files (keychain, metrics, localauth, imageclip, datagrip, fswatch backends) stay out. A function dead only because its sole caller is such a file is not found; a vulnerability reached only from one is not reported. Delete once a macOS CI run covers them.
- **Monaco ships its own DOMPurify 3.4.17 (P839).** `esm/vs/base/browser/dompurify/` is vendored; the root `dompurify` override only replaces the unused npm copy. Both dompurify advisories need `SAFE_FOR_TEMPLATES`, which neither Monaco nor the app sets. Delete once a Monaco release vendors DOMPurify 3.5.0 or later.
- **glob and minimatch moderate advisories stay baselined (P839).** Four keys in `baselines/jsaudit.json`, devDependency path `testcontainers` to `archiver` to `archiver-utils`/`readdir-glob`. Fixes are majors outside `archiver-utils`' `^10` range. Delete when testcontainers moves off that archiver.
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
- **A second close during the Wails flush closes at once.** `CloseGate.Request` in `internal/shell/closeflush.go` lets a repeat close through while the first one still waits for the page's flush, so pending tab state can be lost. The GPUI seam answers a repeat close with the flush's outcome.
- **Review code does nothing in the GPUI app (P964).** No window serves `ade.reviewCode`, so the menu item has its own action with no listener and is greyed. Every other chord item shares the `Shortcut` action, so it looks enabled even where no window serves it. Delete once a window serves code review. The greyed look is unchecked on a Mac.
- **GPUI look: some accepted rows name no value or bound.** In `apps/kira-space-gpui/specs/look/accepted.ts` the rows
  for `editor-list`, `menu-item-(open|remove)-shortcut`, `run-start`, `docker-row-(name|image)`, `diagram-(bar|slice)`
  places and the second `proof-markdown` accept any later drift of their props. The values need a look run.
- **GPUI test host: an unmarked one-character label can go unseen (P970).** `width_probe` in `kira-testhost/src/shaped.rs`
  accepts a lone character that any recorded line holds: GPUI's line wrapper measures characters through the same
  `layout_line` call, once per font and size, and the text system gets no flag telling a measurement from a label.
