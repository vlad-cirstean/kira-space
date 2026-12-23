# Shared primitives

Extend these; never reimplement them. Owner is a repo path or `lib:<name>` (npm package, Go module,
Go standard library package, or JS builtin). Family is the `scripts/dedup/families.ts` id whose
ratchet metric counts hand-rolled copies, `-` for a seam with no pattern.

| Functionality | Owner | Family | Extend when |
|---|---|---|---|
| Agent sandbox tool denials (read-only edits, network-off web tools) | `internal/harness` | `sandbox-denies` | Provider sandbox denial or install prefix: `SandboxDenies`, `InstallPrefix`; only for an owner-picked sandbox, Kira adds no deny of its own (N25); providers keep config dirs, protect lists, `QuietEnv`, `APIHosts` |
| Backend access from Rust | `apps/kira-space-gpui/crates/kira-backend` | - | Any Go call, event, stream or host call from the GPUI app: `Backend`, `start`, `HostCalls`; `fake::Fake` in tests; never a second codec or pipe client |
| Element marks (test id, `data-*`, state, text read from the drawn element) | `apps/kira-space-gpui/crates/kira-ui/src/mark.rs` | - | A view a UI spec must reach: `mark`, `text`, `icon`, `button`, `text_input`; state comes from the element, never an argument |
| Colour, opacity, row height, text scale, focus ring | `apps/kira-space-gpui/crates/kira-ui/src/tokens.rs`, `apps/kira-space-gpui/crates/kira-ui/src/style.rs` | - | Any colour or length of the GPUI app: a `tokens::colours`, `lengths` constant (generated from `tokens.css`), `KiraStyle`, `FocusRing`, `faded`; `scripts/check-tokens.sh` refuses a literal or `.opacity(` outside `kira-ui` |
| Buttons, badges, chips, status dot, spinner with delay, cards, alerts, empty and inline states (GPUI) | `apps/kira-space-gpui/crates/kira-ui/src/controls` | - | A plain control of the GPUI app: `action_button`, `badge`, `status_dot`, `spinner`, `delayed`, `card`, `alert`, `empty_state`; click, Enter and Space go through `press::pressable`, tints through `tone::tint`; never a hand-built `div` button |
| Text inputs, input group, field, search, secret, number stepper, checkbox, radio, switch, toggles, tags, select, inline edit, save bar (GPUI) | `apps/kira-space-gpui/crates/kira-ui/src/forms` | - | A form control of the GPUI app: `form_input`, `input_group`, `field`, `search_field`, `secret_input`, `form_checkbox`, `toggle_group`, `tags_input`, `InlineEdit`, `save_bar`; text editing stays gpui-component's, the token box around it is `input::marked_box`; never a hand-built bordered `div` input |
| GPUI test host (view in a test window, JSON lines) | `apps/kira-space-gpui/crates/kira-testhost` | - | A view a UI spec opens: one arm in `src/views/mod.rs`; a driver need: a command of `docs/architecture/gpui-testing.md`, never a second host |
| Owner sandbox resolver and allowlist proxy (access, harden, network, hosts to a launch policy) | `internal/agentsandbox` | `owner-sandbox` | Every agent launch sandbox: `OwnerPolicy` (`Places.GitRoots` grants the task repos' git dirs), `HostAllowlist`, `StartProxy`; Kira sets no sandbox the owner did not configure (N25) |
| Bound method walk | `internal/boundmethods` | - | Anything that needs the callable methods of the bound services: `Of`; never a second reflection walk over them |
| Byte-budget LRU cache | `internal/bytelru` | `byte-lru` | Any cache bounded by bytes; pick an oversize policy, never a second list |
| Clipboard | `lib:@vueuse/core` | `clipboard` | Copy or read text; `useClipboard`, never `navigator.clipboard` |
| Coalesce in-flight calls | `lib:golang.org/x/sync` | `singleflight` | Concurrent identical calls share one result |
| Config file edit | `internal/configfs` | `config-edit` | Read-modify-save of one config file: `Folder.Edit` (decode check, one conflict retry) |
| Config folder store | `internal/configfs` | - | A folder of config files with list, read, save, hash, watch: `Folder[T]` |
| Debounce and throttle | `lib:@vueuse/core` | `debounce` | Any delayed or rate-limited call in Vue |
| Debounce and throttle (Go) | `internal/fswatch` | `debounce` | Quiet-plus-max-wait timer in Go: `Debouncer`; never `time.AfterFunc` by hand |
| Dialog and modal | `packages/theme/src/components/ui/dialog` | `dialog` | Any modal surface: shadcn-vue `Dialog`, `AlertDialog` |
| DOM event listener | `lib:@vueuse/core` | `listener` | Add/remove listener pair: `useEventListener` |
| Error to IPC code | `internal/ipcerr` | `error-map` | Map a Go error to an IPC code; never a local `errors.As` ladder |
| Event bus | `lib:@vueuse/core` | `event-bus` | In-process pub/sub: `useEventBus` |
| File watching | `internal/fswatch` | `file-watch` | Any fs watch; only it imports fsnotify |
| Git diff and patch | `packages/git-core/src`, `apps/kira-space/internal/gitclient` | `diff` | Diff, patch, hunk logic |
| Hook endpoint (session events, usage) | `internal/harness/hookhttp` | `hook-endpoint` | A provider listener route that takes an agent post: `Handler` for events (decode, answer), `Guard` and `ReadBody` for any other route; never method, terminal header and token checks by hand. The runner relay keeps its own endpoint: it journals and answers from a desktop that may be offline |
| Id generation | `internal/ids`, `packages/shared/ids.ts`, `apps/kira-space-gpui/crates/kira-core/src/ids.rs` | `id-gen` | Any new id |
| In-memory TS cache | `lib:@tanstack/vue-query` | `cache` | Fetched state: TanStack Query cache. Other TS cache with size or ttl: add `lru-cache` first, never a `Map` with hand-written eviction |
| Length-prefixed frames | `internal/lenframe` | `frame-prefix` | Any uvarint(length) framed stream: `Append`, `Read` with a caller limit; never a hand-rolled prefix. The journal keeps its own checksummed records |
| Identifier casing for generated Rust | `apps/kira-space/cmd/genwire/names.go` | `case` | Turning a Go or wire identifier into a Rust one: extend `words` and its casings |
| List virtualization | `lib:@tanstack/vue-virtual` | `virtualization` | Long lists |
| Local storage sync | `lib:@vueuse/core` | `storage-sync` | Persisted UI state: `useStorage` (or `usePersistedState`) |
| Loopback MCP HTTP server | `internal/mcphttp` | `mcp-http` | Any MCP endpoint on 127.0.0.1: `mcphttp.Listen` (bearer check, body cap, cross-origin guard, timeouts) |
| Monaco edit keys and undoable replace | `packages/workbench/src/editor` | `monaco-edit-keys` | Select All, Undo, Redo on a Monaco model; programmatic replace as one undo step: `attachModelEditKeys`, `replaceAsUndoableEdit` |
| Move a live terminal between windows | `internal/terminal/move.go` | - | Hold, Reown, Adopt, Release, Unown plus `createTerminalsStore` prepare, adopt, detach and release; tab move and review agent handoff; never a second protocol |
| Number, date, size format | `lib:Intl`, `packages/workbench/src/behaviour/format.ts` | `format` | Display formats |
| Passive git reconcile | `apps/kira-space/internal/ade/reconcile.go` | - | Any change to task rows from git state: `reconcileRepo`, base follow (`followBases`, `pickBase`), gone rows (`dropGoneRow`) and the lookup flush (`reconcileOnMiss`); never a second follow, adopt or detach path |
| Path match and glob | `lib:path/filepath` | `path-glob` | Path compare or match; never `strings.HasPrefix` on a path |
| Per-repo fan-out of task rows | `apps/kira-space/internal/ade/perrepo.go` | - | Work over several task rows where one repo's rows must stay serial: `perRepo` (bounded by `boardFanOut`, errors by branch id); gather per-key results from workers with `collector`, hand out per-key locks with `keyedMus` (`keyed.go`) |
| Agent approval wait | `apps/kira-space/internal/ade/agentrequest.go` | - | An agent tool call that needs the user's yes: `openAgentRequest` (per-kind cap), `waitAgentRequest` (answer, timeout, ctx), abandon on archive; `create_task` and `worktree.prepare` use it; never a second queue |
| Polling | `lib:@vueuse/core` | `polling` | Repeating timer: `useIntervalFn`, `useTimeoutPoll` |
| Quote and escape | `lib:strconv` | `quote-escape` | Go string quoting |
| Real claude test model | `apps/kira-space/tests/claude/helpers_test.go` | - | Any real claude run in a test: `claudeModel`; never a model literal (check-conventions N24) |
| Resize and intersection observers | `lib:@vueuse/core` | `resize-observe` | Any observer |
| Retry with backoff | `lib:github.com/cenkalti/backoff/v5` | `retry` | Any retry loop |
| Run git | `apps/kira-space/internal/gitclient` | - | Any git spawn: through `Runner` |
| Secret echo spellings | `apps/kira-space/internal/keptvars` | - | Masking a secret's echo forms: `Spellings` per value, `SortPairs` to merge replacer pairs longest first; never a local escape list or pair sort |
| Settings draft diff | `packages/workbench/src/behaviour/draftDiff.ts` | - | Dirty check or patch of a draft against its baseline: `changedLeaves`, `valuesEqual`; never a per-leaf if list |
| Sidecar frames and host calls | `internal/sidecar` | - | Desktop sidecar protocol: `ReadFrame`, `AppendFrame`, `hostcall.Methods` for a new shell call |
| Sidecar dispatch and connection | `internal/sidecar` | - | A backend served over a pipe: `NewServer` (priority writer, streams, event emitter, `Call` to the shell), `NewBindings` for bound services |
| Shell interfaces over host calls | `internal/sidecar/hostadapter` | - | An app interface the desktop shell fulfils (dialogs, clipboard, shortcuts, notify), or the sidecar's window state |
| Spawn a process | `internal/shell`, `apps/kira-space/internal/execcmd` | `spawn` | Build and run a command |
| Studio view runtime | `apps/kira-space/frontend/src/studio/views/shared` | - | Per-view-tab connection gate, runtime and page stores |
| Supervised process run | `internal/procgroup` | `process-run` | Process in own session with timeout and graceful cancel: `RunSession` |
| Task timeline (append, derive) | `apps/kira-space/internal/ade/timeline.go` | - | A task event (step list with substeps, step move, waiting line (`waiting.set`), message): `appendEvent`, never a second log (Kira-observed: `OnFact`/`writeFactItem`, `recordCRTransitions`; `SettleFacts` is the queue barrier); the rail and the canonical step text come from `deriveTimeline` and `FormatSteps` |
| Task waits (derived) | `apps/kira-space/frontend/src/ade/v2/board/needsYou.ts` | - | A task wait Kira can see from its own facts (orchestrator, approvals, PR checks, branch state, sandbox denial): add a `WaitKind` and its derive in `buildNeedsYou`; `AdeTaskStatus.vue` shows the current step, then up to three distinct waits as the task's chips on desktop and phone, `+N` for the rest; the `question` chip opens its session through `askOpenerKey` (desktop only); never a stored wait, never a second chip component |
| Branch list fold (card, panel, phone) | `apps/kira-space/frontend/src/ade/v2/board/branchFold.ts` | - | Which of a task's branch rows show while folded: `foldBranchRows` (cap 5, keep rows, ancestor closure, temp never fills) and `keepShown`; add a keep signal there, never a second fold |
| Task look (card, band head, shelf row, colour ground) | `apps/kira-space/frontend/src/ade/v2/plan/taskGrid.ts` | - | A task surface on desktop or phone: `Card` + `taskGrid` grounds, `AdeDayBandHead`, `rowVariants` banded rows, `ColourBand` heads, `AdeSessionHead`, `eventIcon`, `TASK_KEY` (Jira key look); the phone imports these, never a phone copy (guard U216) |
| Agent mailbox | `apps/kira-space/internal/ade/mailbox.go` | - | Message to a task session: `SendMessage` logs a `message` event, `deliverIfIdle` pastes it to an idle recipient at once, `OnTurnEnd` at a busy one's turn end, `delivered_at` marks it; no second queue. Kira's own requests (rebase, queue, base change, review, approve), supervision notices and the restart brief use it too: `AskOrchestrator`, `postMessage`, `withWaitingMail` (folds the oldest queued mail into the next orchestrator's launch message within `agentmcp.MaxMessageBytes`; the rest waits for its first turn end); never a request queue or a run |
| Start a task agent from the UI | `apps/kira-space/frontend/src/ade/v2/sessions/useAgentStart.ts` | - | Any desktop control that starts a task agent session: services gate, op row, terminal open, Sessions tab; never a second sequence |
| Repo display name (nickname, name, code repo record) | `apps/kira-space/frontend/src/ade/v2/useRepoLabel.ts` | - | Any ADE surface that labels a repo by its code repo id: `useRepoLabel`; never a second local copy of the nickname rule |
| Open a terminal in a window | `apps/kira-space/internal/bridge/windowlaunch.go` | - | Backend-started launch (phone writer, orchestrator spawn or restart): `WindowLaunches.Open` emits to one window and waits for its ack; PTYs stay window-owned |
| Task worktree folder | `apps/kira-space/internal/ade/worktreedir.go` | - | Path of a task's worktree folder `<wt root>/<task id>/`: `TaskWorktreeRoot`; never join `WorktreesBase` and a task id by hand; Kira's own new worktrees go there too |
| Hook message cap | `internal/harness` | `truncate` | An agent message a hook event carries: `TruncateMessage` (200 bytes, rune-safe, ends a cut text with `…`); never a per-provider copy |
| Push channel table | `apps/kira-space/internal/bridge/channeltypes` | - | A new push channel or git event: one row in `Rows` with its payload type; a test fails without it |
| Tooltip body (title, label/value rows, hint) | `packages/theme/src/components/TooltipDetails.vue` | `tooltip-body` | Any tooltip with more than one fact: title, rows, hint; never hand-built markup in `TooltipContent` |
| UI parts table (web class, GPUI mark id) | `packages/workbench/src/testing/ui/driver/parts.ts` | - | A spec must reach an element with no test id on web: one row, `part(name)`; never a class selector in a spec |
| UI spec browser-only helper reads | `packages/workbench/src/testing/ui/webOnly.ts` | - | A support helper that only a browser can serve: `webLocator`, `recordClipboard`, `isMacUserAgent`, `appNow`; never `evaluate` on a neutral `UiPage` (check-conventions N28 keeps it out of specs) |
| UI spec ratchet, lock and pending list | `scripts/checks` | - | A rule on neutral specs (`specNeutral.ts`), on locked spec files (`specLock.ts`) or on tests not yet passing on GPUI (`gpuiPending.ts`); AST reads go through `astWalk.ts` |
| UI spec call matcher | `packages/workbench/src/testing/ui/driver/calls.ts` | - | A backend call answered from a spec's snapshots, on either driver; never a second matcher in a carrier |
| UI spec driver | `packages/workbench/src/testing/ui/driver` | - | A spec or UI support file reads or drives the app: `UiPage`, `UiLocator`, `style`, `scroll`, `clipboard`, `settle`; never `evaluate` in a spec, never a driver name |
| Wire types for Rust | `apps/kira-space-gpui/crates/kira-wire` | - | Any type, method or channel shared with Go: generated, never written by hand |
| YAML edit keeping comments | `internal/configfs` | `yaml-edit` | Change YAML keys in place: `ParseMapping`, `SetKey`, `RemoveKey`, `EncodeYAML` |
| Compile gate (compiles never beside a timed test batch) | `scripts/build-gate.sh` | - | Any command that compiles or a batch that times tests: `batch` or `build`; `scripts/cargo.sh` takes it itself; never a second lock |
| Debounce and interval (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/timer.rs` | `debounce` | Delayed, quiet-plus-max-wait or repeating work in the GPUI app: `Debounce`, `Interval`; never a timer task kept by hand |
| Push events (GPUI) | `apps/kira-space-gpui/crates/kira-query/src/hub.rs` | `event-bus` | Any backend push event in the app: `hub::subscribe`; lost events and a dead backend: `hub::on_resync`, `hub::on_gone`; the only reader of `Backend::events` |
| Server state (GPUI) | `apps/kira-space-gpui/crates/kira-query` | `cache` | Anything fetched from Go that a view shows: `Key`, `Query`, `Mutation`, `hydrate`, `invalidate`; views never see `Backend` or `swr` |
| Shortcut table for Rust | `scripts/generate-shortcuts.ts` | - | A chord or a module's chord list: edit `packages/shared/domain/shortcuts.ts` or `moduleShortcuts.ts`, regenerate; never a Rust copy by hand |
| UI text and formats (GPUI) | `apps/kira-space-gpui/crates/kira-i18n` | `format` | Any message, count, date or list text of the GPUI app: a `catalog::` constant through `Translator::t`, or `kira_core::text::t` in the app (one translator, set with the clock, messages parse once); a `format::` function; the catalog stays `en.json` |
| Wall time, zone and locale (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/clock.rs` | `clock` | Any reading of the time, zone or locale: `Clock::now`, `Clock::zone`, `Clock::locale` |
| Local storage values (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/persisted.rs` | - | A value the web keeps in local storage: `Persisted::read` and `write` under the web's key; never a second file |
| Backend write with pending and error (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/behaviour/action.rs` | - | A view's write or newest-wins request: `AsyncAction::run`, `run_latest`; never a pending flag or task kept by hand |
| Hash-guarded draft (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/behaviour/draft.rs` | - | A form saved against a hash, with Reload and Overwrite on `E_CONFLICT`: `GuardedDraft` |
| Kept view state (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/behaviour/view_state.rs` | - | Filter, scroll or selection of a surface that must outlive its view: `KeptState`; never a static map |
| Chords and commands (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/shortcuts/mod.rs` | - | A key binding, chord text or menu hint: `shortcuts::bind`, `hint`; a handler goes through `commands::Commands::register` with its window; never a binding by hand |
| Log line (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/log.rs` | - | Any diagnostic of the GPUI app: `log::warn`, `log::error`; never `eprintln!` in another module |
| App-wide store held for the app's life (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/stores.rs` | - | An `Entity<T>` every window reads (agent sessions, op log, custom scripts): `Shared::install`, `Shared::get`; never a global of its own per store |
| Open tabs of a window (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/tabs/store.rs` | - | Any open, close, order, preview, dirty-close question or tab save: `TabsStore`; other concerns read tabs through `tabs::TabAccess`, a new kind is a `TabKind`; never a second tab list or save queue |
| Window flush barrier and finished-work future (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/windows.rs` | - | Work a window finishes before it closes: `FlushBarriers::add` returning a `Done`; the open windows, their handles and roles: `windows::Windows`, never a second map |
| Settings and panel layout (GPUI) | `apps/kira-space-gpui/crates/kira-core/src/settings.rs` | - | A setting read or patch: `SettingsStore`; panel sizes and visibility: `layout::LayoutStore`; never a second copy of the backend's state |
