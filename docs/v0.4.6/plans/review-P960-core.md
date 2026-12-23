# Early review of P960 wave 1

- Base commit: `8a926251c` (`chapter/v0.4.6`). Tip reviewed: `b1c10eda9` (`stream/p960`), 27 commits, 139 files.
- Severity: **must** (fix before wave 2 starts), **wave2** (fix inside wave 2, by named owner), **note**.
- Paths are relative to `apps/kira-space-gpui/crates/` unless they start at repo root.
- Verdict: port logic is close to the web. Weak part is the seam to windows: stores exist, but wiring, failure paths and
  second windows are not covered. Wave 2 waits for M1 to M15.

Fixer order: M1 first (hook is red for each `.rs` or `.ts` commit), then M2 to M15 top to bottom. One Sonnet fixer, sequential.

## Must know per stream

| Stream | Findings |
|---|---|
| U1 | W7, W13 |
| U2 | M9 (menu and confirm call order), W13 |
| U3 | M10, W4, W13 |
| V1 | M2, M4 to M15, W1 to W3, W5, W6, W12 |
| V2 | M1 (each harness change needs its own lock commit) |

## Must fix before wave 2

### M1. Spec lock is red at the tip

- Where: `scripts/checks/baselines/spec-lock.json`; 6 files of `kira-testhost`, 5 of `kira-ui/src/mark*`.
- Wrong: `bun scripts/check-conventions.ts` exits 1 with 11 N28 hits, "changed without a lock row". Lock ids of the ten changed
  files equal the base and `mark/fade.rs` is new, so this branch caused all hits.
- Why: `lint:rules` fails, so each later commit with code fails its hook. Lock protects what specs prove.
- Fix: harness owner reads the diff of the 11 files, then `bun scripts/checks/specLock.ts --row "<reason>"` in a commit of its own.
- Owner: wave 1 fixer, as harness owner for that commit.

### M2. Failed or late tab restore overwrites saved tabs

- Where: `kira-core/src/tabs/store.rs:238-253` (`hydrate`), `:134-145` (flush barrier), `:1002-1013` (`next_save`).
- Wrong: `hydrate` logs a failed list call and returns `Task<()>`. Store stays empty. Next open saves only the new tab under the window
  key. Barrier exists from `new`, so a window that closes before `apply_listed` can save an empty list too.
- Also: `next_save` parses its own snapshot with `unwrap_or_default()`. A parse failure would save an empty list.
- Why: user loses all tabs. Web throws, boot fails before mount, nothing is saved.
- Fix: `hydrate` returns `Task<Result<(), CallError>>`. Add `hydrated: bool`. Until it is true no save is queued and a flush answers at
  once. Queue holds `Vec<TabRecord>` beside the compare string. Tests: failed list then open sends no save; flush before restore sends none.
- Owner: wave 1 fixer, `tabs/store.rs`, `tabs/save.rs`.

### M3. `FileStorage::flush` can lose the last write (open item a: finding)

- Where: `kira-core/src/persisted.rs:111-142`, `:165-180`, `:184-193`, `:80-88`.
- Wrong: debounced write clears `scheduled`, then writes in background. `flush` sees `false`, returns, process ends mid-write. With a set
  in between, two writers share one `.json.partial`; older bytes can land last.
- Also: a file that does not parse starts empty, and the next set replaces it for good.
- Fix: one writer lock with a generation number. Each write takes the lock and skips when a newer generation landed. `flush` takes the
  same lock and writes when its generation is newer than the landed one. Before starting empty, rename the bad file to `.json.bad`.
  Test: flush during a held background write ends with the newest bytes.
- Owner: wave 1 fixer, `persisted.rs`.

### M4. Booted stores cannot be reached

- Where: `kira-app/src/slices/app_state.rs:26-30`, `:98`.
- Wrong: `Held { _store }` is private to `kira-app` and has no reader. Views cannot get `AgentSessions`, `OpLog`, `CustomScripts` and the
  other five.
- Why: each V1 host would add its own global.
- Fix: one holder in `kira-core` (for example `stores::Shared<T>`): `install(entity, cx)`, `get(cx) -> Entity<T>`. `follow` uses it.
  Add its `primitives.md` row.
- Owner: wave 1 fixer, new `kira-core/src/stores.rs`, `app_state.rs`.

### M5. Command handlers are app-wide, not per window

- Where: `kira-core/src/commands.rs:12-18`, `:50-52`, `:56-74`.
- Wrong: one handler per `ShortcutId` for the whole app. With two windows the newest registration wins, so a chord in window A runs in
  window B. Closing B leaves A without a handler. Handler gets only `&mut App`, no window.
- Why: web has one registry per page. Each view of wave 2 and P961 on registers here, so signature must settle first.
- Fix: key by window and id. `register` takes the window; handler is `Fn(&mut Window, &mut App)`. Test with two windows.
- Owner: wave 1 fixer, `commands.rs`.

### M6. A chord without a handler is swallowed

- Where: `kira-core/src/commands.rs:50-52`.
- Wrong: `run` returns `false`, result is ignored. GPUI stops an action in its bubble phase (`gpui-0.3.0/src/window.rs:7596`, `:7616`)
  unless the listener calls `cx.propagate()`. Table has plain Return, Escape, F2 and F5.
- Why: Return or Escape can go dead in inputs and dialogs. Web leaves an unhandled key alone.
- Fix: `if !run(..) { cx.propagate() }`. Test: unhandled Escape reaches a key listener.
- Owner: wave 1 fixer, `commands.rs`.

### M7. Chords are never bound, clock never follows the system

- Where: `kira-app/src/main.rs:66`, `:70`; `kira-core/src/shortcuts/mod.rs:183`; `kira-core/src/clock.rs:71`, `:79`.
- Wrong: `shortcuts::bind` has no caller. `Clock::watch_drift` has no caller outside its own file, and focus never calls `check_drift`.
- Why: no chord works in the app. After sleep `now()` is behind, so ages and "just now" are wrong.
- Fix: `main.rs` calls `shortcuts::bind(cx)` before `Commands::install` and holds the `watch_drift` task for the app's life. Focus branch
  in `window.rs:234` calls `Clock::check_drift(cx)`.
- Owner: wave 1 fixer, `main.rs`, `window.rs`.

### M8. Quit flush skips windows without a barrier

- Where: `kira-core/src/windows.rs:258-267`, `:282-300`.
- Wrong: only windows with a barrier answer `Flushed`. Go `Quitter` (`internal/shell/quit.go:172-192`) waits for each live window key.
- Why: a popup, proof or review window without tabs makes each quit wait the full 2 s cap and logs a timeout. Today no window has a barrier.
- Fix: answer for each open window (registry of M11); a window with no barrier answers at once. Test: two windows, one barrier, two answers.
- Owner: wave 1 fixer, `windows.rs`.

### M9. Store calls foreign code while it is leased

- Where:
  - `kira-core/src/dialogs/confirm.rs:92-94` (`ask` runs the previous answer), `:108-116` (`finish` runs answer, then sets `open = false`),
    `accept` from `:118` runs `run`;
  - `kira-core/src/dialogs/context_menu.rs:178-191`;
  - `kira-core/src/tabs/store.rs:469-475`, `:477-497`, `:514`, `:529`, `:430` (kind hooks);
  - `kira-core/src/terminals/registry.rs:179-190`, `:252-268` (sinks).
- Wrong: GPUI panics when an entity is read or updated during its own update. A confirm answer that asks a second question panics; without
  the panic, `finish` would close that second question. A menu item that opens a menu panics. A kind's `is_dirty`, `duplicate` or
  `drop_resources` that reads tabs through `TabAccess` panics, because `AppTabs` reads each store (`tabs/access.rs:68-80`).
- Why: each widget host and tab kind of wave 2 meets this, at run time only.
- Fix: set own state first, then run callbacks in `cx.defer`. For `drop_resources` and cleanups: collect ids, defer. For `is_dirty` and
  `duplicate`, which return a value: state in the trait docs that a hook must not read the tab store, and pass what it needs. Sinks: same doc
  rule, or queue and drain outside the borrow. Tests: answer asks again and second question stays open; menu work opens a menu.
- Owner: wave 1 fixer, files above.

### M10. `TabKind` is narrower than the web's definition

- Where: `kira-core/src/tabs.rs:31-88`; web `packages/workbench/src/tabs/types.ts:5-33`.
- Wrong: `persisted(&self)` takes no tab. Web decides per tab, and Studio keeps incognito tabs out of storage with it. Missing: rail colour,
  badge (icon with tooltip), extra menu entries.
- Why: privacy: an incognito tab would be written to disk. Trait change after U3 and P962 build on it costs more.
- Fix: `persisted(&self, tab: &TabRecord)`. Add `rail_colour`, `badge`, `menu_extras` with empty defaults. Test: one kind, one saved tab,
  one unsaved tab.
- Owner: wave 1 fixer, `tabs.rs`, `tabs/kinds.rs`, `tabs/store.rs`.

### M11. Window roles are incomplete; two window registries

- Where: `kira-core/src/windows.rs:22-29`, `:51-79`, `:87-125`; `kira-core/src/tabs/access.rs:68-74`, `:112-120`; `kira-app/src/window.rs:43-56`.
- Wrong:
  - `resolve` gives `Main` to review, capture, task-files and proof windows, and turns a failed call into `Main` by `unwrap_or(false)`;
  - `TabAccess` has no window. First `Main` store wins, so a link clicked in window B opens in window A;
  - `open` with no store returns an empty id as if it had worked;
  - `kira-core` and `kira-app` each keep a map of key to handle. Nothing fills the first.
- Why: an opened-files window whose role call fails would load main-window tabs and save over them.
- Fix: role per window kind of web `mountShell`. `resolve` returns `Result`. `TabAccess::{list,active_id,open}` take a window key; `open` returns
  `Option<Opened>`. Keep one registry: `kira-core::windows::Windows`; `kira-app` keeps only close state beside it.
- Owner: wave 1 fixer, files above.

### M12. Registries are installed in a boot step that Retry repeats

- Where: `kira-app/src/slices/app_state.rs:41-46`.
- Wrong: Retry installs `Windows`, `FlushBarriers` and `TabStores` again and drops what windows registered. A flush event before the step has no
  reader.
- Fix: install the three in `main.rs` right after `hub::install`. Delete the step.
- Owner: wave 1 fixer, `main.rs`, `app_state.rs`.

### M13. Settings step polls and hides the error (open item e: finding)

- Where: `kira-app/src/slices/app_state.rs:22-23`, `:47-60`; `kira-query/src/hydrate.rs`.
- Wrong: 20 ms poll up to 15 s. A refused `GetAll` waits 15 s, then says "the backend sent no settings". Real error is lost.
- Fix: `Hydrated::ready(cx) -> Task<Result<(), CallError>>`, ends at first value or first error. Step awaits it with the 15 s limit. M2 and
  each later before-mount step use the same call. Test: refused call fails the step at once with its text.
- Owner: wave 1 fixer, `hydrate.rs`, `app_state.rs`.

### M14. Plain subscribers never hear lost events or a dead backend (open item b: finding)

- Where: `kira-query/src/hub.rs:28`, `:59-69`, `:87-90`, `:122`; `kira-app/src/main.rs:95-110`; `kira-core/src/oplog.rs:191-215`;
  `kira-core/src/agents.rs:218-240`.
- Wrong: when the hub lags it drops the queue and emits `Resync`, but `on_signal` is `pub(crate)`. Only hydrated values refetch. `OpLog`, agent
  events, code repos and terminals keep stale state: a finished operation stays "running". Same privacy forces the 500 ms poll.
  `AgentSessions::prune` runs only on a push, not on a refetched list.
- Fix: public `hub::on_resync` and `hub::on_gone`. `main.rs` drops the poll and uses `on_gone`. `OpLog` and `CodeRepos` fetch again on resync.
  `AgentSessions` prunes from its hydrated observer. Test: lag, then a refetched op log.
- Owner: wave 1 fixer, files above.

### M15. No app-wide `Translator` (open item d: finding)

- Where: `kira-app/src/window.rs:270`; `kira-core/src/tabs/kinds.rs`; `kira-i18n/src/translator.rs:88-140`.
- Wrong: each caller builds a translator from `Clock::locale`. Each `t` call parses its message again.
- Why: each V1 host needs text in render. Without one owner the pattern spreads.
- Fix: global in `kira-core`, set beside `Clock::install`: `text::t(cx, message, params)`. Parsed messages are cached inside `Translator`
  (part two may land with W7). Add to the `primitives.md` row. `kira-ui` widgets still take ready text.
- Owner: wave 1 fixer, new `kira-core/src/text.rs`, `kira-i18n`.

## Fix in wave 2

### W1. Boot list has no per-window part (open item i: list incomplete)

- Where: `kira-app/src/slices/app_state.rs:39-70`. File does not mark what is absent. Handover text is the only trace.
- Booted now: settings, custom scripts, mobile access, mobile terminals, keep awake, git credentials, agent sessions, op log, app metrics.
- Absent, against web `mountShell` (`apps/kira-space/frontend/src/main.ts`):

| Scope | Missing |
|---|---|
| App | terminal defaults, ADE read signals, ADE operation mirror, code repos |
| Each window, before mount | `windowsEnsure`, role (M11), mode, layout, tabs |
| Main window | Studio sync, restored repo workspaces, fall-forward to last or first repo, tab inbox, agent arrivals, agent notify focus, app update start and hourly poll, ADE stores when mode is `ade` |
| Opened-files window | pending files, arrival event |
| Git window | `gitWindowReady` |
| Review, capture, task-files, proof | their target or path |

- Wrong: web boots per window, Rust boot is app-wide. `LayoutStore`, `ModeStore`, `WorkspaceStore`, `AppUpdate`, `TabStores::register` have no
  caller outside tests.
- Fix: V1 adds a window boot (`Slice::window_steps(role)`), runs it before the frame shows, and puts later phases' items in that list with owner
  phase.
- Owner: V1, `kira-app/src/window.rs`, `kira-core/src/{boot,slices}.rs`.

### W2. Window open has a race and hides failure

- Where: `kira-app/src/window.rs:87-138`.
- Wrong: entry is added after `opened.await`. A second open of the same key in between makes a second window; a close or title call finds none.
  Failed open is only logged; Go is not told.
- Fix: insert a pending entry first. On failure drop it and report `CLOSED`.
- Owner: V1.

### W3. Work after `run()` does not happen on macOS

- Where: `kira-app/src/main.rs:42-49`, `:86-90`.
- Wrong: GPUI quits through `NSApplication terminate:`, which ends the process. `backend.shutdown()` and exit code 5 after `run` are not reached there.
- Fix: shut the backend down in `on_app_quit`, inside GPUI's shutdown limit. For a crashed backend exit with the code from there.
- Owner: V1. Read from source, not run.

### W4. Reorder logic exists three times; `OptimisticList` is unused

- Where: `kira-core/src/scripts.rs:66-128` (`place_ordered`, own pending list), `kira-core/src/repos.rs:18`, `:133-169` (`move_id`, own rollback),
  `kira-core/src/tabs/store.rs:99-124` (`move_block`), `kira-core/src/behaviour/optimistic.rs` (no caller). Web has one owner, `sortableReorder.ts`.
- Bugs that follow:
  - scripts: with two quick reorders the first answer clears the second's order;
  - scripts: success clears the pending order before the push arrives, list jumps back once;
  - repos: answer is not checked against `seq`, so an old answer wins over a newer order;
  - repos: failure reload passes `|_, _| {}` for removed repos, so their workspaces stay open.
- Fix: `behaviour/reorder.rs` with the three functions; scripts and repos use `OptimisticList`. Row in `primitives.md`, family in `families.ts`
  (`fn (move_id|move_block|place_ordered)` outside owner).
- Owner: V1. U3's sortable reports from-id and to-id only; it writes no order logic.

### W5. Layout lacks visibility of the operations panel

- Where: `kira-core/src/layout.rs:277`. Height exists. Web keeps `panel.operations.visible` per page, unsaved, with toggle, show and
  `menu:toggleOperationsPanel`.
- Fix: local flag, `toggle_operations_panel`, `show_operations_panel`, menu event.
- Owner: V1.

### W6. Quick second write is lost

- `kira-core/src/settings.rs:171`: `patch` while one is pending returns `false`. Second toggle is dropped unless the caller checks. Fix: queue
  patches in order (`OrderedWrites` exists in `behaviour/ordered.rs`).
- `kira-core/src/mode.rs:91-119`: `written` changes only after the answer. A to B to A inside one call leaves backend at B. Fix: set at send, restore
  on failure.
- Owner: V1.

### W7. Work repeated in render

- `kira-i18n/src/format.rs:105`, `:257`, `:373`: new ICU formatter per call. One per row and frame in lists. Fix: cache formatters in `Translator` by
  locale and kind.
- `SettingsStore::get` (`settings.rs:156`), `LayoutStore`, `CustomScripts::scripts` and `collections` (`scripts.rs:67-81`), `MobileAccess::status`: full clone per
  read. Fix: return a reference or `Rc`.
- Owner: V1; `kira-i18n` part before P961 lists.

### W8. Terminal registry

- `kira-core/src/terminals/registry.rs:180-186`: `receive` owns `output` and still clones `bytes`, on the output hot path. Destructure.
- `:145-156`: `begin_claim` marks `Running` at once; `end_claim_failed` leaves that session although its doc says "leaves no trace". Web stays
  `starting` through the claim. Keep `Starting` until `replay_adopted`; correct doc.
- Glue is absent (open item j): backend calls, defaults, event subscription, move between windows. Plan gives the screen to `kira-terminal` and the move
  to P963; no phase names the glue. Name it in `P960.md` or `SPEC.md`.
- Owner: terminal phase; line for the glue: runner.

### W9. Stores that are only partly there (open item j)

- `kira-core/src/oplog.rs:19`: `SHOW_BACKGROUND_KEY` has no user, flag is never read or saved.
- `kira-core/src/scripts.rs:57`: `problems` and secret-storage state of the snapshot have no accessor.
- Running operations: struct only, no builder and no caller. Web `runningOps` builds it.
- `kira-core/src/tabs/repo.rs:186-192`: reveal is an event only. If the view is not mounted yet, column is lost; web keeps a pending reveal
  (`views/repo/reveal.ts`). Keep one pending reveal per tab.
- Other modules of the plan's C2 and C3 lists have a counterpart.
- Owner: V1 for op log and running operations; P961 for reveal.

### W10. Update popup acts on each poll

- Where: `kira-core/src/update.rs:99-131`, `:134-148`.
- Wrong: web acts when available, target or dismissed changes. Rust acts on each hourly status: it closes a dialog opened by hand and raises the same
  prompt again.
- Fix: keep the last tuple, act on change only. Start and hourly poll have no caller (W1).
- Owner: V1.

### W11. Query routes fetch too much, one key missed

- Where: `kira-query/src/channels.rs:59`, `:82`, `:84`, `:88`.
- Wrong: task board and sessions pushes invalidate all of `AdeTaskService`; web marks only affected families and task ids. `REPO_CONFIG_CHANGED` misses the
  repo list key. Web debounces database audit.
- Fix: narrow by payload when ADE views land. Add the repo list key now.
- Owner: ADE phase; one-line key: V1.

### W12. Repeated helpers

- Fire-and-log: `update.rs:217`, `workspace.rs:57`, and hand-written in op log cancel, mobile reclaim, agent focus report, credential answer. One
  `client::fire(call, scope, what, cx)`.
- `canonical_path`: `tabs/repo.rs:86` and `terminals/registry.rs:70` hold the same body (open item c). One function. NFC: finding, not
  accepted, since a macOS path in decomposed form would miss its repo. `icu_normalizer` 2.4.0 is in `Cargo.lock` already; lock owner adds it as a
  direct dependency.
- Web link check: `kira-app/src/host.rs:207-212` repeats `external::is_web_url` (`external.rs:11`).
- Owner: V1.

### W13. Colour guard has gaps (open item f)

- N31 `colourHits()` in `scripts/check-conventions.ts` returns nothing. **Decision: delete it** with its call and comment. `check-tokens.sh` owns the rule.
- `check-tokens.sh` misses `hsl(`, `Hsla {`, `Rgba {`, and GPUI's named colours (`gpui::red()`, `gpui::white()`, `gpui::black()`). Extend the pattern.
- Header of `check-conventions.ts` says N1-N29; N30 exists.
- Owner: U0 or runner, before U1 to U3 land.

## Notes

- `Done` (`kira-core/src/windows.rs:136`) never ends when its worker is dropped. Add a guard that finishes on drop.
- `windows.rs:282-318`: two flush handlers repeat one body. Fold when fixing M8.
- `kira-app/src/window.rs:212`: hide minimises, so a hidden window stays in the Dock. P963 owns the platform part.
- `CustomScripts`, `MobileAccess`, `MobileTerminals`, `KeepAwake`, `GitCredentials` do not notify when their value changes; `AgentSessions` does. Render
  reads are tracked by GPUI, `cx.observe(&store)` is not served. Make uniform.
- Hub gives each event to each subscriber with a name compare; payload is cloned only on match. Fine until subscriber count grows.
- `KeptState` global is never installed outside tests; V1 installs it beside `Persisted`.
- `log_filter.rs:12-34` leaves the `B` of a charset escape (`ESC ( B`).
- `format.rs`: `weekday_names` has no narrow form; currency symbol side is a hand list that treats `pt-BR` and `es-MX` as Europe; `join_sentences` is
  English only.
- `kira-ui/src/mark.rs:59`: `assert!` on a mark name runs in release. Names are static; use `debug_assert!`.
- `Secret` in `git_credential.rs` is not wiped from memory, and generated wire args derive `Debug`. No backend log line prints args.

## Rulings on open items

| Item | Ruling |
|---|---|
| a, flush during write | Finding M3 |
| b, 500 ms crash poll | Finding M14 |
| c, NFC | Finding W12 |
| d, translator | Finding M15. Hard-coded "(Working Tree)" and "file(s)" in `kinds.rs` equal the web's: accepted |
| e, settings poll | Finding M13 |
| f, N31 | Delete, W13 |
| g, `kira-core` to `kira-ui` dependency | Accepted. V1 adds it with its first use; `lint:crates` allows that direction |
| h, harness tokens and theme | Accepted while examples use them. `harness/src/{tokens,theme}.rs` parse the same CSS at run time, so values cannot drift; names can. Remove with the last example |
| i, boot list | Incomplete, W1 |
| j, C3 leftovers | W8, W9 |
| k, `Call::answered` | Accepted as code: `fake.rs:320` uses it. Warning comes from builds without the fake: gate `backend.rs:137` with the same feature |

## Areas without a finding

- Tab rules (preview cohort, pinned, close question, save retry) match `createTabsStore.ts`; tests assert results, not calls.
- Custom `Saves` queue instead of `OrderedWrites`: justified. It drops equal snapshots and joins waiters.
- Close decision: unknown answer holds the window. Host calls are real or answer `E_UNAVAILABLE`. Link schemes are limited to http and https.
- Boot order and isolation of optional steps; agent activity reducer; op log merge; approvals; behaviour helpers except W4.
- Redaction: `Debug` of secrets, approval inputs and query keys is masked and tested.
- No `unsafe` and no input-driven panic found in `kira-core`, `kira-app`, `kira-query`, `kira-ui`, `kira-i18n`. One debug panic for a missing message
  parameter is in the plan.
- Guards are real: N29 and N30 have specs that hit and miss; family `clock`; `lint:crates` (run: 16 crates pass); `check-tokens.sh` (run: passes, gaps in W13).
  `lint:crates` runs in `scripts/rust-check.sh`.
- `kira-ui` tokens fail the build on unknown names. i18n build rejects bad keys and collisions.
- Two `Done`-like futures: only one found (`windows.rs`). `kira-app` lifecycle has no second flush barrier.

## Not verified

- No cargo build, test or app run by hand (`prepare-worktree.sh` built the web and Go parts for the hook; `lint:crates` read cargo metadata). Panics of M9, swallow of M6 and exit path of W3 are read from source.
- Not read: `kira-query/src/{acceptance,error}.rs`, `kira-i18n` test bodies and `format-cases.json`, most of `kira-testhost`, bodies of
  `tabs/tests.rs` (names and rig only), docs diffs other than `primitives.md`.
- Look of icons, fonts and theme; compile time of the catalog; behaviour with two real windows.

## Codegraph queries

21 calls of `codegraph_explore` on the main checkout:

1. mountShell main.ts frontend boot order stores hydrate
2. useTabsStore hydrateTabs closeTab openPreview pinned flush save tabs store
3. repoTabs openRepoFileTab openRepoDiffTab tabKinds TAB_KINDS title duplicateState
4. hydrateThenSubscribe subscribeKept installAdeSignals reconnect
5. Lifecycle flushBeforeClose WindowFlushed Flushed quit wait timeout windows internal/shell
6. useSettingsStore hydrateSettings patchSettings settingsDomain defaults useLayoutStore hydrateLayout patchLayout
7. useWorkspaceStore openRepos isRepoWorkspace useModeStore setMode openWorkspace closeWorkspace
8. registerCommand runCommand useShortcuts keydown matcher preventDefault packages/workbench/src/shortcuts
9. requestReveal consumeReveal reveal store canonicalPath openTerminalTab closeRepoWorkspace
10. installAdeReadSignals invalidateTaskFamily onGitRepoChanged invalidateQueries prompts tasks board
11. createAgentSessionsStore agentActivity reduce agent event prune sessions focus report
12. createOpLogStore hydrateOps opLog cap merge op:update op:batch clear
13. createTerminalsStore openTerminalSession adoptTerminalSession replayAdopted failAdopt terminal output buffer exit
14. useAppUpdateStore appUpdate dismissedVersion popup later checkForUpdates raise prompt dialogOpen
15. moveId reorder sortable placeOrdered useReorder list drag reorderScripts reorderCodeRepos
16. formatDuration formatBytes formatRelative formatCount formatDateTime packages/theme/src/format.ts number
17. TAB_KINDS persistable title railColor badge menuExtras TabKindDef dropResources tabKinds.ts
18. logError workbench bridge log setLogSink reportError console log backend
19. SETTINGS defaults settingsDomain DefaultSettings kira-core settings defaults SettingsStore patch
20. Quitter flushThenQuit liveWindowKeys WindowKeys NewQuitter flush timeout windows alive
21. useTabRuntimeStore pendingReveal requestReveal consumeReveal RepoFileView reveal line column
