# GPUI frontend migration: master plan

Base: `942668b10` (`chapter/v0.4.6`). Input: [`gpui-findings.md`](gpui-findings.md). Phase ids `M1`, `M2`, … are
placeholders; the orchestrator gives them `P` numbers. Each phase still gets its own Opus plan.

| Label | Meaning |
|---|---|
| (measured) | Run in the container, here or in the PoC |
| (counted) | Output of a command in this repo, 2026-12-22 |
| (source) | Read in repo or crate source, not run |
| (estimate) | Arithmetic on stated inputs |
| not tested | Nobody ran it |

## 1. Goal and owner decisions

Replace the desktop Vue frontend with a GPUI one. Go stays the backend for now.

1. Work stays in chapter v0.4.6. Phases are appended to its `SPEC.md` after the owner answers section 11.
2. The existing Playwright UI specs run against web and GPUI. Web timing lives in the web adapter only.
3. Specs that need no picture run in-process on GPUI: no window, no X server. Few run on a renderer. Fewest on a Mac.
4. Then the frontend moves.
5. Last, the desktop Vue and TS code and the web test adapter go.
6. **The phone app stays as it is**: web, Vue and TS, with its specs and every shared file it imports. Decision 5 covers the
   desktop only. Section 5.1 lists what goes and what stays.
7. Look is almost the same as today. Small differences are fine. No pixel chase.
8. Least wall-clock time, fewest test runs, batched.
9. Six parallel agents for this migration (overrides the 3-stream cap, this chapter only).
10. Go backend moves to Rust later. Seam is built now. No Tauri.

The findings report said no-go for three reasons: no measured gain, cost, and terminal, git graph and macOS untested.
The owner chose to go on. M1 tests the untested parts first, before any bulk work.

## 2. Findings

### 2.1 Specs by tier

Method (counted): a script parsed each spec with `@babel/parser`, followed helper calls through `tests/ui/support` and
`packages/workbench/src/testing/ui`, and put each test in the strongest tier it reaches. Helper reach is conservative: a
test counts as geometry when any helper it can call measures. Loops count once. The script saw tests in 417 of 429 spec
files; the other 12 build theirs in a form it does not parse.

| Tier | Meaning | Tests | Share |
|---|---|---|---|
| Behaviour | Text, state, calls, focus, keys | 1,683 | 73 % |
| Geometry | `boundingBox`, `toHaveCSS`, `getComputedStyle`, client rects | 515 | 22 % |
| Web only | Injects DOM, reads style sheets, `DataTransfer`, observers | 91 | 4 % |
| Pixel | `screenshot` | 10 | 0.4 % |
| Total | `apps/kira-space/tests/ui` | 2,299 | |

By area (counted):

| Area | Files | Behaviour | Geometry | Web only | Pixel |
|---|---|---|---|---|---|
| ade | 107 | 601 | 94 | 20 | 4 |
| other top level | 52 | 300 | 67 | 10 | 0 |
| repo, git, graph, review | 44 | 140 | 42 | 10 | 2 |
| api, http, grpc, collections | 26 | 155 | 33 | 2 | 0 |
| studio e2e | 21 | 50 | 0 | 4 | 0 |
| grid | 18 | 0 | 44 | 13 | 0 |
| approvals | 17 | 81 | 15 | 2 | 0 |
| connection | 14 | 71 | 12 | 0 | 0 |
| settings | 11 | 44 | 1 | 4 | 0 |
| dbmcp | 10 | 46 | 7 | 0 | 0 |
| automations | 8 | 24 | 6 | 0 | 0 |
| console, SQL, autocomplete | 8 | 0 | 59 | 8 | 0 |
| proof | 7 | 33 | 9 | 3 | 2 |
| docker | 5 | 31 | 4 | 1 | 0 |
| terminal | 3 | 1 | 12 | 1 | 0 |
| other studio | 66 | 106 | 110 | 13 | 2 |

Outside `tests/ui` (counted): `tests/visual` 31 spec files (72 tests seen, 70 pixel), `tests/screenshots` 14 shot files (35
tests, all pixel), `tests/mobile` 27 specs (phone, stay web), `e2e-real` 8 specs.

### 2.2 What blocks a spec from running on GPUI unchanged

| Fact | Count |
|---|---|
| Specs that import `test` and `expect` from the shared `fixtures` file | 428 of 429 |
| Behaviour tests with no `evaluate` and no CSS class selector | 983 (43 % of all tests) |
| Behaviour tests with no `evaluate` but a CSS class or xpath selector | 520 (23 %) |
| Behaviour tests that reach `evaluate` | 180 (8 %) |
| Selector uses: `data-testid` | 4,616 |
| Selector uses: built from variables | 2,964 |
| Selector uses: CSS class or tag | 1,210 (13 % of 9,030) |
| Selector uses: other attribute, xpath | 205, 35 |
| Tests using role, text, label or placeholder lookup | 143 |
| `waitForTimeout` in spec files | 70 in 28 files |
| Tests using the page clock | 25 |
| `page.route` call sites | 3; one of them is the shared mock transport |

Two readings:

- One import point means the driver can change in one place. No hand rewrite of 429 files.
- 13 % of selectors use web vocabulary (`.view-lines`, `.xterm-rows`, `.slick-row`, `.monaco-host`, `.status-dot`). Those
  need a neutral name. The rest keeps `data-testid`.

### 2.3 Surfaces

Desktop web code: 769 Vue files, 191,465 TS and Vue lines, tests excluded (counted, P956). Phone's own 3,373 lines are not in it.

| Surface | Lines | Main content | GPUI base |
|---|---|---|---|
| `packages/theme` | 7,342 | 152 component files, tokens, i18n, format | `gpui-component` button, input, dialog, popover, tooltip, tabs, table, switch |
| `packages/workbench` shell parts | 12,052 | Components, state, behaviour, tabs, shortcuts | `tab`, `status_bar`, `title_bar`, `resizable`, `list`, `tree` |
| `packages/workbench` features | 15,719 | Automations 6,063, environments 3,422, terminal 1,142, approvals, prompts, settings | `form`, `setting`, own code |
| `frontend/src/ade` | 27,690 | Board, plan, panel, review, notes, sessions | Own views on the shared widgets |
| `studio/views/grid`, `shared/slick` | 7,871 | Data grid | PoC grid on `DataTable` |
| `studio/views` rest | 28,656 | Console 6,436, documents, stream, http, grpc, cell editor, key-value | Shared grid and editor |
| `studio` rest | 26,284 | Project tree, connections, api, approvals, proof | `tree`, `form`, `dialog` |
| `packages/git-ui`, `git-core` | 23,565 | Commit graph, diff, changes, git logic | Own graph drawing, `diff` |
| `frontend/src/views`, `repo` | 8,987 | Repo files, blame, settings views | Editor |
| `packages/docker-ui` | 6,524 | Containers, logs, exec | Shared widgets, terminal |
| `frontend/src` other | 11,045 | Bridge, state, workbench, hosts, capture, config sync | Core crates |
| `shared`, `git-ipc`, `api-core` | 15,730 | Types, schemas, request logic | Generated types plus ports |

Heavy web libraries, files importing them (counted): `monaco-editor` 24, `sortable` 13, `slickgrid` 11, `tiptap` 4, `xterm` 2,
`mermaid` 1. State: 113 `defineStore(`, 121 `useQuery(`, 172 `useMutation(` lines.

### 2.4 Bridge

| Item | Count | Label |
|---|---|---|
| Bound Go services (`Wired.Bound()`) | 60 | counted |
| Exported methods on `*Service` types in `internal/bridge` | 452 | counted by grep |
| Methods in the spec mock name table | 461 | counted; includes services outside `bridge` |
| Event channel constants in Go | 93 | counted |
| Git RPC requests | 69, plus 6 events and 1 stream | counted |
| Engine stream ops | 9 (`data:*` 7, `cache:*` 2) plus `ping` | counted |
| Binary streams | 2 (`engine`, `gitgraph`), FlatBuffers | source |
| FlatBuffers schemas | 2 files, 196 lines, 31 declarations | counted |
| Vue and TS files that touch the bindings | 13 directly, 151 with `bridge/control` | counted |
| Go files that import Wails | about 33, 19 of them in `internal/shell` | counted |

### 2.5 Shared fixtures already exist

- `internal/flowtest/contract.go` `Contract()` compares what Go returns with `apps/kira-space/tests/contract/<scenario>.json`.
  The UI specs read the same files through `packages/workbench/src/testing/ui/contract.ts`.
- 305 files, 1,438 keys: 355 methods, 288 argument records, 37 git requests, 20 events, 14 HTTP routes (counted).
- `internal/adapterhost/testdata/frames/` holds 8 golden binary frames (tabular, document, key-value, stream). The Go test
  encodes them and the TS decoder spec reads them back (source).
- `internal/ipcfixture` pins engine frames per database. 66 mask fixture pairs pin the TS and Go mask twins.
- `internal/flows/coverage` fails when a bound method or git request has no flow test.

So the owner's idea holds: back end and front end already share input and output. The Rust side becomes one more reader.

### 2.6 GPUI in-process facts

All source, crates.io `gpui` 0.3.0, none run yet:

- Feature `test-support` exports `TestAppContext` and `HeadlessAppContext`.
- `TestAppContext::build_with_text_system` accepts a real text system. `CosmicTextSystem` gives real glyph widths, so
  geometry tests can run in-process too. The default text system measures nothing.
- Test calls exist for keys, text, mouse, resize, scale, clipboard, prompts, file dialogs, notifications, opened URLs.
- `advance_clock` skips timers. No sleep is needed.
- `HeadlessAppContext::with_platform(…, current_headless_renderer)` plus `capture_screenshot` renders without a window. On
  Linux it returns a wgpu renderer. Pictures may then need no Xvfb either. M1 tests that.
- `debug_bounds` needs debug assertions. We keep the PoC `mark` function instead.

## 3. Reuse search

Read `docs/architecture/primitives.md`, `scripts/dedup/families.ts` (40 families), PoC sources, and ran
`codegraph_explore` on contracts and mocks, `appwire`, stream registration, shell windows and UI fixtures.

| Need | Hit | Fit |
|---|---|---|
| Driver commands | `poc/gpui/harness/src/hook.rs`, `specs/driver.ts` | Extend. Same JSON lines serve the window hook and the in-process host. Driver's 50 ms polling goes |
| Element marks | `hook::mark`, `Node` | Extend `Node` with an attribute map, role, label, state |
| Look compare | `poc/gpui/specs/compare.ts`, `gpui-reference.shot.ts` | Reuse as is, more screens |
| Tokens | `harness/src/tokens.rs` reads `tokens.css` by name | Reuse. The phone keeps `tokens.css`, so it stays the one source |
| Spec entry | `packages/workbench/src/testing/ui/fixtures.ts` `createUiFixtures` | Extend with a `driver` option. No second fixture file |
| Mock answers, hold, release, call log | `packages/workbench/src/testing/ui/mockRuntime.ts`, app wrapper, `mockStream.ts`, `gitStreamMock.ts` | Keep in TS. Split matching from `page.route`. No Rust copy |
| Selector engine | `css-select` 6.0.0 (BSD-2-Clause, already in the tree through other packages) | Use with a custom adapter. Run here: descendant, `:has`, `:not`, custom `:has-text` all matched (measured) |
| Shared fixtures | `flowtest.Contract`, `contract.ts`, golden frames | Extend with a Rust reader |
| Method list | `flowtest.BoundMethods` (reflection over `Bound()`) | Extend. Generator and dispatcher walk the same list |
| Go wiring | `appwire.Build`, `Options`, `ShellHooks`, `appevent.Emitter` | Reuse whole. Sidecar supplies its own `Options` |
| Stream serving | `bridge.ServeEngineStream`, `ServeGitGraph` over `StreamSession` | Reuse. Sidecar implements `StreamSession` like the in-memory pipe in `flowharness` does |
| Framing | `internal/runner/proto` `WriteFrame`, `ReadFrame` (uvarint length) | Partial. Messages are CBOR with a type registry and a 1 MiB cap; our lanes carry JSON and FlatBuffers. Split out the length-prefix part with a caller limit, both use it |
| Process link | `internal/runner/transport` `Link`, `ProcStdio` | Idea fits, code does not: Rust is the client here |
| PoC Go sidecar | `cmd/gridsidecar`, 2 HTTP routes | Replaced by the full sidecar, then deleted |
| Schema code generation | `scripts/generate-wire.sh`, flatc 25.9.23 | Extend with `--rust` |
| Message catalog | `packages/theme/src/i18n/en.json`, 5,127 keys, Go reader `catalog.go` | Same file, Rust reader. Library `rust-i18n` serves `gpui-component`'s own texts only: our file uses vue-i18n plural forms and is shared with Go and the phone |
| Unused-file check | `knip` (`lint:dead`) | Reuse to compute the removal list, section 5.1 |
| Event bus, debounce, virtual list, clipboard, dialogs | VueUse, TanStack, shadcn-vue | Web only. Rust owners below |

New Rust owners. Each gets a `primitives.md` row and, where a pattern can express it, a Rust pattern in `families.ts`, in the same
commit. Existing web rows stay while the phone uses them.

| Functionality | Rust owner |
|---|---|
| Server state, cache, single flight, invalidation | `kira-query` |
| Debounce, interval | `kira-core::timer` on the GPUI executor |
| Dialog, menu, popover, tooltip, tabs, form field | `kira-ui` over `gpui-component` |
| Long list | `gpui-component` `virtual_list` |
| Data grid | `kira-grid` |
| Editor, diff | `kira-editor` |
| Format, plural, message | `kira-i18n` |
| Element mark | `kira-ui::mark` |

## 4. Architecture

### 4.1 Layout

Production home: `apps/kira-space-gpui/`. PoC harness and examples move there with `git mv` in M2 and `poc/gpui` ends. Reason
against a root `crates/`: one app uses them, and the Go and bun builds stay untouched.

| Crate (`crates/`) | Content | Depends on |
|---|---|---|
| `kira-wire` | Generated types, FlatBuffers readers, contract reader | none |
| `kira-backend` | `Backend` trait, sidecar client, fake for tests | wire |
| `kira-query` | Query cache | backend |
| `kira-i18n` | Catalog, plural, format | none |
| `kira-ui` | Tokens, theme, widgets, `mark`, hook protocol | i18n |
| `kira-core` | App state, windows, tabs, shortcuts, slice registry | ui, query |
| `kira-grid`, `kira-editor`, `kira-terminal`, `kira-graph` | Heavy widgets | ui |
| `kira-shell` | Title bar, status bar, settings, approvals, prompts | core |
| `kira-ade`, `kira-ade-task` | Board and plan; panel, files, review, notes | core, editor, terminal |
| `kira-data` | Grid, console, documents, stream, key-value views | core, grid, editor |
| `kira-api` | HTTP, gRPC, collections | core, editor |
| `kira-connect` | Project tree, connections, proof | core, editor |
| `kira-git` | Git and repo views | core, graph, editor |
| `kira-ops` | Docker, automations, environments, hosts, capture | core, terminal |
| `kira-app` | Binary: window host, platform, sidecar start | all |
| `kira-testhost` | Binary: in-process test host | all, `test-support` |

Rules: a slice crate never depends on another slice crate. Shared pieces move down into `kira-core` or a widget crate.
`kira-testhost` is a separate binary so `test-support` never enters the shipped build.

### 4.2 State and server data

- One GPUI `Entity` per concern replaces one Pinia store. The one-concern rule stays.
- `kira-query` replaces TanStack Query: key, stale time, shared in-flight call, cancel on drop, invalidate by key prefix,
  optimistic write with rollback, event channel to key map. Requirement: it must run on the GPUI executor so tests can move
  the clock. No such crate is in our local registry; crates.io was not searched. The M4 plan searches first.
- Views read entities and queries. No view calls `Backend` directly; a guard checks it.

### 4.3 Backend seam and transport

```
kira-app (Rust, GPUI)
  views -> kira-query -> trait Backend
                          |- Sidecar   child Go process, stdio
                          |- Fake      test host, answers from the spec
                          `- Native    later, Rust in-process
```

`Backend` surface: `call(method, args)`, `events()`, `open_stream(name)`, `serve_host(calls)`. Typed functions per method are
generated on top of it.

**Transport: child Go process over stdin and stdout.** Length-prefixed frames, one byte for the lane: control JSON, event JSON,
host call JSON, engine bytes, git graph bytes. Existing FlatBuffers frames pass through unchanged. Logs go to a file and stderr.

| Option | Verdict |
|---|---|
| Child process, stdio | Chosen. No port, no token, dies with the parent |
| Loopback HTTP and WebSocket (`-tags server` build) | Works today, without auth (source). For M1 spikes only |
| Go linked in-process (`c-archive`) | Rejected. Two runtimes and their signal handlers in one process, one crash takes both, builds tied together |
| gRPC or similar | Rejected. JSON shapes and FlatBuffers exist and are pinned by fixtures |

Cost, named: one more process and one local copy per message. PoC pages took 1 to 6 ms over loopback HTTP (measured, P953).
Stdio latency is not tested. M1 gate: p95 of a small call at or under 2 ms.

Go side: `apps/kira-space/cmd/kira-backend` calls `appwire.Build` with sidecar `Options`. A reflection dispatcher over `Bound()`
serves calls. `Emitter` writes the event lane. `Dialogs`, `Clipboard`, `ShellHooks` become host calls answered by Rust. First
frame is a handshake with protocol version, schema hash and app version; a mismatch refuses to start.

The phone server lives in the Go process and keeps working: `appwire.Options.MobileAssets` takes the built phone files. Today only
`main.go` embeds `frontend/dist-mobile`. Go cannot embed from a parent folder, so M2 adds one small Go package beside `dist-mobile`
that both binaries import. No phone source changes.

### 4.4 Types and fixtures, no drift

1. `cmd/genwire` (Go, reflection over `Bound()`, a channel-to-type table and the git RPC table) writes Rust `serde` types and typed
   call functions. `generate-wire.sh` adds Rust FlatBuffers readers.
2. CI regenerates and fails on a diff.
3. Rust test 1: every contract key of the 305 files decodes into its generated type and encodes back equal.
4. Rust test 2: the 8 golden frames decode field by field. The same `.bin` files the Go test writes.
5. Go flow tests keep asserting the contracts. UI specs keep feeding from them.

A Go change moves the contract and fails the Go flow test. New contract with old types fails test 1. New types fail the Rust
build. New meaning fails the UI spec. No layer can move alone. Unknown fields fail in tests and are ignored in the shipped app.

Event payloads: the 93 channel constants need a payload type each in the channel table. M2 fills it; a Go coverage test fails
on a channel without a row.

**Phone and desktop twins.** Phone keeps 57 `ade/v2` files, 6,454 lines, whose logic the desktop also has in Rust: plan order, branch
fold, waits, labels. Two copies can drift. Pure functions of that set get shared JSON cases under
`apps/kira-space/tests/twins/`, read by a TS unit test and a Rust test, like the 66 mask pairs. M5 stream 5 writes them.

### 4.5 Theme, text, look

- `kira-ui` loads `tokens.css` at build time and exposes names. `check-tokens.sh` extends to `.rs`: no raw colour outside `kira-ui`.
- `en.json` stays the one catalog, in place. A build script makes key constants, so a missing key fails the build.
  `check-catalog --unused` also scans `.rs`.
- Look gate: `compare.ts` per screen, rule from P955: equal within 1 px or an accepted row with a reason. Layout and colour
  groups, not pixels. About 40 screens (estimate: the 31 visual specs plus main screens they miss).

### 4.6 Tests

One spec, one interface, two drivers.

```
spec.ts  ->  fixtures.ts (page, control, stream, expect)
               |- web:  Playwright Page, page.route, polling and waits     (deleted in M11)
               `- gpui: JSON lines -> kira-testhost   in-process, tier A
                                   -> kira-app --hook  real renderer, tier B
tests/mobile -> Playwright Page, own mockServer                            (stays)
```

**Interface.** `UiPage` and `UiLocator` are TS types cut from Playwright's own `Page` and `Locator`. Playwright objects satisfy them
without a wrapper. The GPUI driver implements the same names.

| Group | Members |
|---|---|
| Find | `locator` (attribute selectors, `:has`, `:has-text`, `:visible`), `getByTestId`, `getByRole`, `getByText`, `getByLabel`, `getByPlaceholder`, `filter`, `nth`, `first`, `last` |
| Act | `click`, `dblclick`, `hover`, `fill`, `press`, `type`, `focus`, `dragTo`, `mouse.*`, `keyboard.*`, `setViewportSize` |
| Read | `innerText`, `inputValue`, `getAttribute`, `count`, `isVisible`, `boundingBox` |
| Expect | `toBeVisible`, `toHaveText`, `toContainText`, `toHaveCount`, `toHaveAttribute`, `toBeFocused`, `toBeDisabled`, `toHaveValue`, `poll` |
| New, replace `evaluate` | `style(locator)`, `scroll(locator)`, `clipboard.read`, `clipboard.write`, `settle(reason)` |
| Mocks | `control`, `stream`, `gitStream`, `emitWailsEvent`: same objects, other carrier |

**How the GPUI driver works.** Playwright Test stays the runner; no browser starts. One test host process per worker. Each test
opens a fresh app context in it.

1. Driver sends an action. Host simulates the input and calls `run_until_parked`.
2. If views called the backend, host returns the open calls. Driver answers them from the spec's mocks. Repeat until none is open.
3. Host returns a tree of marked nodes: id, attributes, text, role, state, bounds, style.
4. `css-select` matches selectors on that tree, in TS.
5. An assertion checks once. If it fails and a timer is pending, the clock jumps to it, up to the same total time a web assertion
   may wait. Then it fails. No sleeping, no polling.

This is the small shim: the spec pushes data into the in-process app through the fake `Backend`. A held answer stays held, so
loading states test the same way as on web.

**Waits.** The 70 `waitForTimeout` calls, the drag delays, `toPass` and frame waits become `settle(reason)` or move inside helper
bodies of the web driver. On GPUI `settle` is `run_until_parked` plus due timers.

**Names.** GPUI marks carry `data-testid` and the same `data-*` and `aria-*` attributes as the Vue element. CSS class uses get a neutral
part name through `part('grid-row')`: the web driver maps it to `.slick-row`, GPUI marks it directly. One table,
`testing/ui/parts.ts`. Shared Vue files the phone imports are not edited for this; the table covers them. Mark text, colour and state
come from the drawn element; a view cannot pass them. A click hit-tests and fails on a covered or disabled target. Panic, logged
error or missing mock fails the test.

**Migration path for 429 files: adapter plus codemod, no hand rewrite.** Reason: 428 files share one import; 983 tests need little
or no edit, and 520 need class names replaced. A codemod (on `@babel/parser`, already in the tree) does types, `waitForTimeout`,
class selectors and the common `evaluate` shapes. Agents convert the residue by directory. The web run stays green all along,
since web objects pass through.

**Tiers.**

| Tier | Runs | Content | Needs |
|---|---|---|---|
| A | `kira-testhost`, `TestAppContext`, real glyph widths | Behaviour and geometry, about 2,200 tests | Fonts |
| B | Off-screen renderer; Xvfb hook only for real windows, focus, X input | About 115 pixel tests plus look compare | lavapipe |
| C | Owner Mac | About 15 steps by hand | Mac |

Tier A time: about 2 min for all on 4 workers (estimate: 2,200 tests at 200 ms each; the per-test time is an assumption, M1 measures
it). Web today: 10 CI shards of about 8 minutes of tests each (source: comment in `pr.yml`).

**The 91 web-only tests.** Each gets one of two fates in M3, in a list the reviewer reads: keep the user-visible claim as a tier A
test, or web only and deleted in M11 with a reason. Real performance tests (frame probes) become benches.

**Not ported yet.** A spec whose screen is not built is listed in `gpui-pending.json`. The list may only shrink; a ratchet
fails CI on growth. M9 needs it empty. It is a build-order list, never a way to hide a red test.

**Spec lock.** After H1 only the harness owner changes specs, fixtures, driver or `parts.ts`, with a reason in the lock file. No
spec names a driver.

**`e2e-real`** (8 specs) runs the Go `-tags server` build in a browser. M9 points it at `kira-app` with the real sidecar.

**Rust unit tests** only by the repo bar: graph lanes, SQL split, grid clipboard, query cache.

### 4.7 System features Wails gives today

| Feature | Today | GPUI | State |
|---|---|---|---|
| Menus | Wails menu | `set_menus` | Source |
| Open and save dialogs | Wails | `prompt_for_paths`, `prompt_for_new_path` | Source |
| Notifications, click answer | Wails, `desknotify` | `show_system_notification` | Source |
| Tray icon | None used | None in `gpui` | Not needed |
| Clipboard, images | Wails, Go | `ClipboardItem` | Text measured in the PoC; image not tested |
| Several windows, tab move, close hold, quit gate | `internal/shell` registry | `open_window`, own registry in `kira-core` | Not tested |
| Quick capture popup | macOS non-activating panel | `WindowKind::PopUp` sets `NonactivatingPanel` | Source |
| Global shortcut | Wails | None found in the `gpui` platform trait | Needs a crate; `global-hotkey` not verified. M1 |
| Files opened from Finder, reopen | Wails events | `on_open_urls`, `on_reopen` | Source |
| Wake from sleep | Wails event | `on_system_wake` | Source |
| File drop | Wails | `ExternalPaths` | Source |
| Title bar inset, window drag | CSS `wails-drag` | `traffic_light_position`, `start_window_move` | Source |
| Links in browser | Wails | `open_url` | Source |
| File watching, keep awake, keychain, update, phone server | Go | Stay in Go | As a child process: not tested on macOS |
| Texts | vue-i18n | `kira-i18n` | M4 |

### 4.8 Packaging and CI

| Topic | Today | After |
|---|---|---|
| Bundle | One `.app` for macOS arm64, ad-hoc signed, `.dmg` 16 MB, budget 300 MB | Same bundle id, Rust main binary, `kira-backend` and the runner binaries beside it |
| Size | 42 MB app | Up to about 40 MB more (estimate: PoC release binary 40 MB stripped, minus the desktop web bundle) |
| Update | `install.sh`, release index, contract marker 2 | Unchanged; Go drives it |
| Signing | `sign-bundle.sh` | Signs one more nested binary |
| Release | `release.yml`, macOS build job | Adds `cargo build --release`; time on macOS not tested |
| Phone build | `build:mobile`, embedded by Go | Same, embedded in `kira-backend` |
| Linux, Windows | Not shipped | Question 1 |

CI jobs go into `pr.yml`. That workflow already has `workflow_dispatch`, so it can run on the chapter branch without a PR:

| Job | Runner | Content |
|---|---|---|
| `rust-check` | Linux | fmt, clippy, unit, contract and frame tests, generated-code diff |
| `gpui-a` | Linux, 2 shards | Tier A |
| `gpui-b` | Linux | Tier B and look compare |
| `gpui-mac` | `macos-26` | Build, start, tier A smoke |
| `phone` | Linux | `mobile-ios`, `mobile-insecure`. No workflow names these projects today (counted: 0 hits) |

- The chapter never opens a PR, so heavy runs start by dispatch on `chapter/v0.4.6`.
- Cache: one entry per OS, keyed on `Cargo.lock` and toolchain. A Linux release entry is about 0.68 GiB compressed (measured, P956) of
  a 10 GB repo limit. Workspace crates are not cached. No sccache: dependency reuse covers most of the cold build.
- `kira-testhost` is built once and handed to both shards.
- Affected runs: `rust-check` runs changed crates and dependents. Tiers A and B always run whole in a batch.

Guards that extend to Rust:

| Guard | Rust form | Phase |
|---|---|---|
| biome lint | `rustfmt`, `clippy -D warnings` | M2 |
| knip | `dead_code` as error, `unreachable_pub`; tool for unused dependencies chosen in M2 | M2 |
| `lint:dup` | jscpd on Rust plus Rust patterns in `families.ts`; jscpd 5.4.3 reads Rust; config and pre-push need `.rs` | M2 |
| `lint:licenses` | Cargo metadata against the same allow list; MPL-2.0 needs review, GPL fails | M2 |
| `lint:deps` | Crate rule: no slice to slice | M2 |
| `check-tokens`, `check-catalog`, `check-conventions` | Scan `.rs` | M4 |
| pre-commit | `cargo fmt --check` and `cargo check -p <touched>`; tests stay out | M2 |
| Skips | `scripts/checks/skips.ts` adds `.rs`: `#[ignore]`, `todo!`, `unimplemented!` | M2 |
| Test code in views | `check-conventions.ts` rule: hook features and test ids only in `kira-ui::mark` and test host; no spec names a driver | M2 |
| Hook scope | `scripts/hook-scope.sh` learns `Cargo.*` | M2 |
| Spec lock | New `spec-lock` check: file hashes of `tests/ui`, `tests/contract`, driver, `parts.ts` against H1; each change needs a reason row | M3 |
| Conversion compare | One-off before and after codemod: test titles, `expect` count, matcher names, expected literals | M3 |
| Blank app | Tier A against a host that draws nothing; every test must fail | M3 |
| Call trace | Web run saves channel plus arguments per test; GPUI run reports missing or different ones. Untested idea; drop if over 5% of tests differ harmlessly | M3 |

## 5. Phases

Order is table order. Streams run inside a phase. Web lines are counted. Agent hours are Rust lines at 0.5 to 1.0 of the web lines
(ratio from the findings) at the PoC rate of about 1,750 lines per hour per agent. That is what the PoC did on easy code: a
floor, not a forecast. Hours of phases without web lines are plain guesses.

| Id | Goal | Needs | Streams | Web lines | Agent hours (estimate) | Heavy batch |
|---|---|---|---|---|---|---|
| M1 | Spikes and gate | - | 3 | - | 4 to 6 | one macOS CI build |
| M2 | Workspace, sidecar, types, guards | M1 go | 2 | - | 4 to 6 | none |
| M3 | Specs run on both drivers | M2 | 1, then 6 (TS only) | - | 6 to 10 | H1 |
| M4 | Core and shared widgets | M3 | 3 | 37,726 | 7 to 14 | none |
| M5 | Wave 1: heavy widgets, shell, board | M4 | 6 | 54,743 | 16 to 31 | H2 |
| M6 | Wave 2: all other screens | M5 | 6 | 98,996 | 28 to 57 | H3 |
| M7 | Windows and system integration | M6 | 2 | in M5, M6 | 3 to 5 | none |
| M8 | Look and performance pass | M7 | 6 | - | 4 to 8 | none |
| M9 | Parity: pending list to zero | M8 | 6 | - | 6 to 12 | H4 |
| M10 | Package, updater, owner Mac check | M9 | 1 | - | 2 to 3 | release dry run |
| M11 | Remove desktop Vue and TS, Wails, web driver | M10 go | 1 | about 170,700 deleted | 2 to 4 | H5 |
| M12 | Docs, primitives, guards final | M11 | 1 | - | 1 | none |
| M13 | Delta review and fixes | M12 | 1 | - | 2 to 3 | H6 |

M4 hours leave out 12,854 web lines in `shared` and `git-ipc`, mostly types that become generated code.

**Wall time** (estimate): writing on the critical path of M4 to M6 is 12 to 23 hours: 24,872 lines over 3 streams, then the
longest stream of M5 (13,564) and M6 (18,988), at both ratios. M1 to M3 add about 5 to 7, M7 to M13 about 10 to 18 with CI waits.
Total about 27 to 48 hours of agent wall time. It prices no owner wait and no failed spike.

No close phase, PR or merge: the chapter's standing owner rule. Question 2 covers shipping.

### 5.1 What goes and what stays (M11)

Phone keep set, counted by following every import (type imports too) from `frontend/mobile` and `tests/mobile`:

| Stays untouched | Files | Lines |
|---|---|---|
| `apps/kira-space/frontend/mobile`, its Vite and TS config | all | 3,373 |
| `apps/kira-space/tests/mobile` | 27 specs, 4 helpers | |
| `packages/theme` TS and Vue | 110 | 3,916 |
| `packages/theme` CSS (7 files), `en.json`, `catalog.go` | | 100 Go files import `catalog.go`'s package |
| `packages/shared` | 57 | 5,909 |
| `packages/workbench` | 48 | 3,630 |
| `frontend/src/ade/v2`, with `tones.css` | 57 | 6,454 |
| `frontend/src/state` (reached from test helpers only) | 2 | 874 |
| Shared code total | 274 | 20,783 |
| Test helpers the phone specs import: `contract.ts`, `adeV2.ts`, `taskKey.ts`, `tests/support/*`, `styleProbe.ts`, and what those reach | about 25 | |

| Goes | Note |
|---|---|
| `frontend/src` except the files above, `index.html`, `vite.config.ts`, desktop `tsconfig.json` | `tsconfig.mobile.json` extends nothing, so it stands alone |
| `packages/git-ui`, `git-core`, `git-ipc`, `docker-ui`, `api-core` | No phone source file imports them (counted) |
| Rest of `packages/theme`, `workbench`, `shared` | |
| `apps/kira-space/main.go`, `internal/shell`, `internal/appshell`, Wails, generated bindings | Wails-free pieces that Go still uses move first |
| npm packages only the desktop used: Monaco, SlickGrid, and what `knip` names | Vue, Pinia, TanStack, Tailwind, xterm stay for the phone |
| Web driver: `page.route` carrier, `mockStreamBrowser.js`, web column of `parts.ts`, drag and wait code, `ui` web shards, `tests/visual` web baselines, `ipc-frontend` project | Rust frame tests take over the pinned engine frames |

- Rough result: about 170,700 of 191,465 desktop lines go, 20,783 stay (counted, import graph).
- **Exact list comes from `knip`, not from this table.** M11 makes the phone build, phone specs, GPUI specs, `site/` and scripts the only
  entry points. What `knip` calls unused goes. Hand picking is not allowed.
- Web adapter after M11: only what phone specs use. They drive a plain Playwright `Page` against their own `mockServer.ts`. They
  reach the Wails mock only because `adeV2.ts` imports `emitWailsEvent`; that call goes to the neutral carrier, so `page.route` mocking
  goes completely. WebKit install stays.
- Phone gate: `typecheck:mobile`, `build:mobile` and all 27 phone specs green after every removal commit. No diff in
  `frontend/mobile` or `tests/mobile`.
- Before M11 no phase edits a file in the keep set, except `adeV2.ts` and helpers in M3, additive and with phone specs run.
- TS that stays besides the phone: UI specs with the GPUI driver only (the owner asked to remove the web adapter *from* the Playwright
  tests, so the specs stay), `site/`, repo scripts.

### 5.2 M1: Spikes

Spike code stays in `poc/gpui/examples`. Gate in section 9.

| Stream | Owns | Proves |
|---|---|---|
| A | `examples/testhost`, `poc/gpui/specs`, stdio probe | In-process host on `TestAppContext` with real glyph widths; two real web specs through the facade, one behaviour and one geometry; time per test; off-screen screenshot without Xvfb; stdio call latency |
| B | `examples/terminal` | `alacritty_terminal` 0.26.0 on a PTY: vim, full-screen redraw as `claude` does, colours, selection, scrollback, resize, links, paste. Throughput: 50 MB of output |
| C | `examples/graph`, `examples/windows`, CI job | Commit graph with `PathBuilder` at 50,000 rows; menus, dialog, popup, two windows, global shortcut; build and start on `macos-26` |

`Cargo.lock`: B adds `alacritty_terminal`, C a shortcut crate. Both land in one commit before the streams start.

### 5.3 M2: Workspace, sidecar, types

| Stream | Owns |
|---|---|
| A (Go) | `cmd/kira-backend`, `cmd/genwire`, framing split in `internal/runner/proto`, channel table, phone asset package |
| B (Rust) | `apps/kira-space-gpui/` layout, `kira-wire`, `kira-backend`, guards, `pr.yml` jobs |

First commit fixes the frame format and one hand-checked generated service; both streams start from it. This phase adds **all**
planned dependencies to `Cargo.lock`, so waves never touch it. Gate: contract round trip on all 305 files; `kira-backend` boots on a
temp home; a Rust test calls one method per service (60); the phone page loads from `kira-backend`; review of `kira-backend` and
`genwire` closed.

### 5.4 M3: Specs on both drivers

- Step 1, one agent: split `mockRuntime.ts` into matcher and carriers, `UiPage` types, GPUI driver, `kira-testhost`, `parts.ts`, codemod,
  pending list. Desktop-only Vue files get missing `data-testid`s here, the last planned Vue edit.
- Step 2, six agents, TS only, no cargo. Spec files by directory and name: `ade` first half; `ade` second half; other top level; repo,
  git, settings; studio api, http, grpc, connection, dbmcp; other studio. `support/` belongs to the step 1 agent.
- Step 3: harness review, conversion differences, blank-app run, fates of the 91. Then H1, then lock.
- 22 test files import from `frontend/src` (counted): what they need moves to `tests/support`, unless it is in the phone keep set.
- Gate: H1. Full web suite and phone specs green once; GPUI driver proven on the M1 screens.

### 5.5 M4: Core and shared widgets

| Stream | Owns | Replaces (web lines) |
|---|---|---|
| A | `kira-query`, `kira-core`, `kira-app` boot | Bridge 2,265, state 3,213, workbench state, bridge, tabs, shortcuts, prompt 3,498 |
| B | `kira-ui` (tokens, widgets, forms, dialogs, menus, tooltips, toasts) | Theme 7,342 |
| C | `kira-i18n`, `kira-ui` list, tree, pickers, panels, split views | Workbench components 5,507, behaviour 2,423, lib 624 |

Generated instead of written: `shared` 9,609, `git-ipc` 3,245. B lands the `kira-ui` skeleton first; C then adds only its own modules.
Gate: a widget gallery binary, its look compare, shared-widget specs in tier A. Full review of `kira-query`, `kira-core`, `kira-ui`
closed before the freeze. **Freeze after M4:** `kira-ui`, `kira-core` and
`kira-query` change only through one owner agent.

### 5.6 M5: Wave 1

| Stream | Owns | Content | Web lines |
|---|---|---|---|
| 1 | `kira-grid`, `kira-data/grid` | Grid: paste past the end, filter, sort, menu, copy formats, foreign keys, masks | 7,871 |
| 2 | `kira-editor`, `kira-data/console` | Editor, diff, completion, hover, find in diff, console | 8,567 |
| 3 | `kira-terminal`, `kira-shell/window` | Terminal, title and status bar, panels, workbench | 5,336 |
| 4 | `kira-graph`, `kira-git/state` | Commit graph, git state, git logic with its testdata | 13,564 |
| 5 | `kira-ade` | Board, plan, links, sessions; twin cases for the phone | 11,618 |
| 6 | `kira-shell` rest | Settings, approvals, prompts, restore, kept values | 7,787 |

An agent that finishes first takes the next M6 slice whose needs are met. Streams 1 and 2 have little line count and the most own
drawing work; expect them above ratio 1.0.

### 5.7 M6: Wave 2

| Stream | Owns | Content | Web lines |
|---|---|---|---|
| 1 | `kira-data` rest | Shared view parts, cell editor, documents, stream, key-value, browse, definition | 16,618 |
| 2 | `kira-api` | HTTP, gRPC, collections, curl and Postman import | 13,604 |
| 3 | `kira-git` views | Changes, diff, branch dialogs, repo files, blame | 18,988 |
| 4 | `kira-ade-task` | Task panel, files, review, notes, pull requests | 16,072 |
| 5 | `kira-connect` | Project tree, connections, mask review, proof | 14,891 |
| 6 | `kira-ops` | Docker, automations, environments, hosts, config sync, capture | 18,823 |

M4, M5 and M6 add up to 191,465, the whole counted surface.

Shared files in both waves, additive lines only: `kira-app/src/slices.rs` (one line per slice), `en.json` (new keys rare),
`gpui-pending.json` (each stream deletes its own specs). Workspace `members` is filled in M2.

**Slice loop, same for every slice:** read the Vue source and its specs, port logic, build view with marks, `cargo check`, run its
own specs in tier A, commit, next slice. A slice is 1,000 to 3,000 web lines. After commit, every 2 to 4 slices append a packet line
to the review file and go on. Fix open findings at the next slice boundary.

**Slice dependencies:** `kira-ui` and `kira-core` before all; grid, editor, terminal and graph before the screens that embed them;
everything in M6 is independent of the rest of M6.

### 5.8 M7 to M13

- **M7** stream A: window registry, tab move with a live terminal, close hold, quit gate, popup, proof and files windows. Stream B:
  menus, notifications, shortcut, file open, wake, drop, sidecar restart after a crash.
- **M8** look compare over all screens, six agents by area; grid, editor and terminal benches against the M1 numbers.
- **M9** remaining specs and the 91 web-only decisions closed. Full run on both drivers from one commit: same scenario list, both
  green. Last use of the web driver. Review of sampled and skipped packets and all harness changes since the lock.
- **M10** bundle, signing, `install.sh`, `verify-packaging.sh`, release dry run, owner check list (tier C), one phone paired against the
  new app. Upgrade test: data written by the last Wails release opens in the new app.
- **M11** removal by section 5.1, one commit per package.
- **M12** architecture docs, `primitives.md` (web rows marked phone where only the phone uses them), `families.ts`, `DEV_ENVIRONMENT.md`,
  `PACKAGING.md`, proposal for the `CLAUDE.md` Frontend section (web rules then cover the phone only).
- **M13** one delta round: fix commits since their packet, M8 to M12, duplication across crates.

## 6. Test runs

| When | What | Cost |
|---|---|---|
| Edit loop | `cargo check -p <crate>` | 2 to 4 s for a small rebuild (measured, PoC) |
| Commit | Hook: fmt, check touched crates | Seconds |
| Slice done | Its own specs, tier A | Seconds to 1 min (estimate) |
| Stream done | Tier A of its area, once | About 1 min (estimate) |
| Phase done, streams landed, no important finding open | Heavy batch in CI | One dispatch |
| Nightly | None. Same commit twice proves nothing new | - |
| Owner Mac | After M1, at M10 | 30 min each (estimate) |

Planned heavy batches:

| Batch | After | Web suite | Phone specs | Tier A | Tier B | Mac build | Go suite |
|---|---|---|---|---|---|---|---|
| H1 | M3 | yes | yes | driver smoke | - | yes | yes |
| H2 | M5 | - | - | yes | yes | yes | - |
| H3 | M6 | - | - | yes | yes | yes | - |
| H4 | M9 | yes | yes | yes | yes | yes | yes |
| H5 | M11 | gone | yes | yes | yes | yes | yes |
| H6 | M13 | gone | yes | yes | yes | yes | yes |

- Six planned heavy runs. Budget two fix rounds each: at most 18 in total (estimate). Full web suite: 2 planned.
- For contrast: one heavy run per stream and phase would be 41 (sum of the streams column, M2 to M13), all with the web suite.
- The web suite does not run in M4 to M8 because no Vue file changes there. A Vue fix taken from `main` runs only its own specs.
- Nobody runs Xvfb, the web suite or a cold cargo build locally in a stream.

**Red batch.** One triage agent collects every failure of the whole run, groups by crate, and writes the list to
`plans/`. Shared-crate causes go to that crate's owner first. Then slice owners fix in parallel, tier A only. One push, one new
run. A tier A failure must reproduce in-process with the same command; if not, it is a harness bug and has priority.

## 7. Resources

Container: 4 cores, 15 GB RAM, 19 GB free disk (measured).

| Item | Size | Label |
|---|---|---|
| Worktree without `node_modules` | 0.4 GB with a 0.34 GB code index inside | measured |
| `node_modules` | 1.2 GB | measured |
| Cold cargo target, dev | 1.9 GB; 2.4 to 3.2 GB with a second feature set | measured, PoC |
| Six full copies of worktree, modules and target | 21 to 29 GB | estimate; does not fit |

So streams share one warm base through overlay mounts:

- `warm/` holds one built target directory and one `node_modules`, read-only, made after each `Cargo.lock` change.
- Each stream mounts it as the lower layer with its own upper layer. Overlay on this disk works and leaves the base untouched
  (measured, one small file). Cargo on top of it is not tested; M2 tests it. Fallback: plain copies and 3 streams.
- Six streams then need about 8 to 10 GB (estimate: worktrees 2.4, base 3.1 to 4.4, changes 0.4 per stream).
- Upper layer over 1 GB: remount fresh.

| Phase | Streams | Cargo jobs per stream | Note |
|---|---|---|---|
| M1 | 3 | 2 | Separate targets, up to about 9 GB |
| M2 | 2 | 4 | One Go, one Rust |
| M3 | 1, then 6 | - | TS only in step 2 |
| M4 | 3 | 2 | |
| M5, M6 | 6 | 1 | Plus one reviewer, two when a writer slot is free; it runs cargo only for seeded breaks |
| M7 | 2 | 2 | |
| M8, M9 | 6 | 1 | One testhost link at a time (`flock`) |
| M10 to M13 | 1 | 4 | |

Honest limit: with 6 streams on 4 cores, builds queue. Agents spend most time reading and writing, and touched crates are small, so
6 should hold; not tested. Rule: when a `cargo check` of one touched crate takes over 60 s twice in a row, drop to 4 streams. A second
container for streams 4 to 6 removes the limit.

Landing: streams rebase one at a time in the order they finish. Only listed shared files may conflict.

## 8. Backend to Rust later

| Step | Changes | Stays |
|---|---|---|
| Now | Go child process behind `Backend` | - |
| Service by service | `Backend::Native` answers a method in Rust, the rest goes to Go. One router table | Views, queries, specs, contracts |
| Last service | Sidecar and transport removed | Types: Rust becomes the source, generator retired |

- Contract files are plain JSON with no Go in them. A Rust service must pass the same file before its row flips.
- Host calls (`Dialogs`, `ShellHooks`) are one trait on the Rust side already.
- Services sharing state (SQLite, terminals) move as one group. The order is a later plan.
- The phone talks HTTP to the backend. Its 14 contract routes let a Rust server replace the Go one without phone changes.
- No view may know which side answers. A dependency rule keeps `Sidecar` private to `kira-backend`.

## 9. Risks and gates

**Gate G1 after M1.** All must hold, else stop and report.

| Check | Go when | If not |
|---|---|---|
| In-process host | Two real specs pass with no change but imports; median under 300 ms per test | Window hook for all; test time grows, plan changes |
| Off-screen screenshot | Picture equals the Xvfb one within the compare rule | Tier B under Xvfb as in the PoC. Not a blocker |
| Terminal | Full-screen TUI correct, selection and paste work, 50 MB output without a stall over 100 ms | Terminal in its own webview window with xterm; if that fails too, no-go |
| Git graph | 50,000 rows, draw p50 at or under 16 ms under llvmpipe | Pre-rendered tiles, then simpler lanes |
| macOS | Builds and starts in CI | No-go |
| Sidecar call | p95 at or under 2 ms | Unix socket pair |
| Global shortcut | One crate, open licence, works | Small macOS call of our own |

**Hybrid fallback, checked in source only.** `gpui-webview` 1.1.0 (`wry`) puts a native view over the window. On our `gpui` backend it
covers GPUI menus and popovers, and it does not work on Wayland. So a hard screen can live in its own window. One window mixes
both only where nothing overlaps the page. Not run.

| Risk | Handling |
|---|---|
| `gpui` 0.3.0 and `gpui-component` 1.x are weeks old | Exact pins (`=`). No bump during M2 to M9. One bump phase after M9 if needed. Fork only for a blocker, patch kept in the repo |
| Library bug in `gpui-component` | Wrapped by `kira-ui`, so one place changes |
| IME, dead keys | Not testable headless. Owner checks after M1 and at M10 |
| Real frame rate, RAM, CPU | Owner Mac after M1. Findings section 9 has the commands |
| Keychain asks again for a new binary | Possible with ad-hoc signing; test at M10 with the same item name |
| Sidecar crash | Restart, reload queries, mark its terminals ended |
| Zed's own editor, terminal and git crates | GPL. Never used; licence guard enforces it |
| Specs pass on marks while the screen is wrong | Marks take bounds and text from the drawn element, not from state; tier B compares the look; reviewed in M3, blank-app run, 3 seeded breaks per packet |
| `main` moves on meanwhile | Question 2. UI commits on `main` are listed and ported in M9 |
| Phone breaks during removal | Phone gate on every M11 commit |
| Phone and desktop logic drift | Twin cases, section 4.4 |
| Ratio 0.5 to 1.0 is wrong | Compare actual with estimate after M4 and M5; re-split M6 if over 1.0 |
| Editor gaps: completion, hover, regex find, Mongo and Redis colours | Planned in M5 stream 2 as own work. Mongo: JavaScript grammar. Redis: small own tokenizer |

## 10. Decisions made here

1. **Phone stays as it is (owner decision).** Removal covers the desktop only, computed by `knip` from the phone's entry points. No phone
   file moves; `en.json` and `tokens.css` stay in `packages/theme`.
2. Specs keep Playwright's shape; the driver swaps at the one import 428 files share. Cheapest path, web stays green.
3. Playwright Test stays the runner for GPUI. Sharding, reports and fixtures exist.
4. Mock answers stay in TS and reach the app over the driver pipe. No second matcher in Rust.
5. `css-select` matches selectors on the mark tree. No own selector parser.
6. Geometry tests also run in-process with real glyph widths. Only pixel tests and real windows need a renderer.
7. Go runs as a child process over stdio. No port, no token.
8. Rust types come from Go by reflection. Same method list the coverage test uses.
9. The 305 contract files are the shared truth; Rust reads them too.
10. Production code in `apps/kira-space-gpui/`, one crate per slice, no slice-to-slice dependency.
11. `en.json` stays the only catalog; own small reader, because Go and phone share the file and its plural form.
12. Own `kira-query`, unless M4 finds a crate that runs on the GPUI executor.
13. All dependencies enter in M2, one lock change.
14. Heavy tiers by CI dispatch on the chapter branch, inside `pr.yml`.
15. Exact version pins; no bump during the waves.
16. No mixed windows. New app is a separate binary until cutover, then replaces the old one in one step.
17. Unsigned ad-hoc bundle and `install.sh` stay as today.
18. Six streams only for M3 step 2, M5, M6, M8 and M9. Earlier phases have too much shared code.
19. The PoC does not live on: harness moves, an example goes when its crate exists.
20. Review runs in rolling packets per [`gpui-review-strategy.md`](gpui-review-strategy.md); specs are locked after H1.

## 11. Questions for the owner

**Q1. Which desktop platforms ship first?** Today only macOS arm64 ships.

- **A (default): macOS arm64 only.** Linux runs in tests only.
- B: also Linux. Adds packages, an updater path and Wayland checks to M10.
- C: also Windows. Adds the above plus Go backend work: terminal, keychain and sandbox there are not checked.

**Q2. What happens on `main` while this runs?** The chapter has a no-merge rule. Every desktop UI change on `main` must be built twice.

- **A (default): desktop UI freeze on `main`.** Only fixes there, old app keeps shipping. New app ships once, at cutover, when you
  lift the rule. Phone work can go on.
- B: no freeze. Features go on; each adds a port to M9. End date moves with them.
- C: merge early, new app hidden as a second binary. You get test builds sooner; lifts the no-merge rule now.

**Q3. Will you check on a Mac before the big waves?** Frame rate, real memory, typing feel and IME cannot be tested here.

- **A (default): yes, about 30 minutes after M1.** M2 to M4 go on meanwhile, M5 waits for your yes.
- B: share a folder from your Mac, so the agent runs the measurements. You only judge the feel.
- C: skip until M10. Faster start; a bad result then costs most of the work.

**Q4. Task notes and diagrams.** Notes use a rich-text editor, proofs use Mermaid. No ready part for either was found in the
GPUI libraries.

- **A (default): notes become Markdown text with a preview; Mermaid shows its source with "Open in browser".** Little extra work.
- B: build both natively. Adds roughly one more stream to M6 and an open risk for Mermaid.
- C: put both in a separate web window. Keeps the look, keeps a browser part in the app.

**Q5. How much accessibility?** GPUI has roles and labels; nobody tried a screen reader.

- **A (default): every control has role, name and keyboard path, checked in tier A.** No screen-reader promise.
- B: VoiceOver must work on the main flows. Adds a Mac pass per area to M8.
- C: keyboard only. Saves little, since the tests use the same names.
