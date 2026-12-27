# v0.4.6

Chapter v0.4.6 (patch), branch `chapter/v0.4.6`, no tag. First phase `P952` (highest phase: `P951`, chapter v0.4.5
close). Starts from `main` at v0.4.5 (`eba4907e7`). The prepared contracts and reduction chapter follows as
`docs/v0.4.7/SPEC.md` on `chapter/v0.4.7`.

Owner request 2026-12-22: an experiment, not a rewrite. Try GPUI (Zed's UI framework) as the desktop UI with the Go
backend as a sidecar, as a proof of concept. The two hard parts are the SQL grid and the text editor. Build both
standalone, measure, and report; the current app and its UI stay untouched.

Owner rule 2026-12-22 (this chapter only): never close it. No close phase, no history block, no PR, no merge, no tag.
The owner reviews the result first and decides. Overrides the "Chapter end" and "Closing a chapter" rules for this
chapter. Work and push on `chapter/v0.4.6` only. Never touch `main`.

Owner request 2026-12-22, after the PoC (`plans/gpui-findings.md` said no-go; owner overrides): migrate the desktop
frontend to GPUI in this chapter. Plan: `plans/gpui-migration-plan.md`; phases P957 to P971 are its M1 to M13, in order, plus P969 (CI).
Binding decisions, where they differ from the plan's defaults the line here wins:
- Existing Playwright UI specs run against web and GPUI; web-only waits stay in the web adapter; specs that need no
  rendering run headless in-process.
- Up to 6 parallel streams for this migration (overrides the 3-stream cap).
- Mobile app, its specs and the shared code it imports stay untouched.
- Platforms: macOS arm64 only. Desktop UI freeze on `main` (fixes only); one cutover.
- No owner Mac check before the large phases; no phase waits for one (M5 does not wait).
- Notes: render Markdown; editing is the simplest option (plain Markdown text with preview).
- Mermaid: render natively with the Rust crate chosen by comparison in P957.
- Accessibility: keyboard only.
- Look almost the same as today; small differences are fine.
- At the end remove desktop Vue/TS, Wails and the web test driver.
- Go backend stays; the seam must allow a later Rust backend. No Tauri.
- No more macOS CI runs in this chapter. CI run 1 is the only Mac build; the next is the owner's own.
- All development and testing happens on the cloud box; no waiting for CI. Full runs, heavy batches included, run
  locally. Overrides the `CLAUDE.md` rule that full test runs happen only in CI, for this chapter only.
- 6 writers as planned. While writing they run only `cargo check` and targeted specs, queued on one shared
  `CARGO_TARGET_DIR` (no disk for six). After streams land, one runner does the full build and the grouped heavy batch;
  failures go back to the file's owner. Writer count drops only when build queueing is measured to be the bottleneck.
- Review runs per `plans/gpui-review-strategy.md` (owner adopted 2026-12-22). Reviewers are beyond the 6-stream cap. Departs from
  `docs/WORKING_AGREEMENT.md`'s single end-of-chapter review, for this chapter only. P957 predates it and is unchanged.
- P960 runs in parallel with the rest of P959 (owner, 2026-12-23). Nothing from it merges before P959's test batch is done.
  A next phase's plan starts only once the current phase is built and only validation or fixes remain.
- Never compile while tests run.
The "never close, no PR, no merge, no tag" rule below still holds.

Environment facts (checked 2026-12-22 in the cloud container): default Rust 1.97 cannot build `gpui-macros` 0.3.0
(`trim_prefix_suffix` unstable), so `poc/gpui/rust-toolchain.toml` pins 1.100.1; `Xvfb`, `libvulkan` present; software Vulkan
needs `mesa-vulkan-drivers` (lavapipe, `VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json`) and works under
`xvfb-run` (`llvmpipe`, Vulkan 1.4); `gpui` 0.3.0 resolves from crates.io (it depends on `accesskit`). about 20 GB disk free
(cold target dir 1.9 GB, cargo registry 1.3 GB, toolchain 600 MB); the link also needs `libxkbcommon-x11-dev`: keep the cargo target dir small and clean it when it nears the limit. Software rendering proves look and behaviour
only; real RAM, CPU and frame times need the owner's machine (`request_computer_folder`, owner approves).

Standing rules: Rust crate lives in its own directory `poc/gpui/`, outside the Go and bun builds; nothing in the app
imports it. Only fully open-source dependencies, licence checked per crate and feature (gpui, gpui-component,
alacritty_terminal, ropey, tree-sitter, similar): list each in the findings. Each plan names the reuse search (what
`gpui-component` already gives) and every hand-written part. Keep it simple; every phase ends with a screenshot
(`xvfb-run`, llvmpipe) saved under `poc/gpui/shots/` and read by the implementer.

Batch: P953 and P954 run as two parallel streams after P952 (own crates modules, no shared file but the workspace
`Cargo.toml` members list).

| # | Phase | Status |
|---|-------|--------|
| P952: GPUI harness | Standalone cargo workspace `poc/gpui/` with pinned `gpui` and `gpui-component`; one window with the app's dark theme tokens and Inter; `scripts/run-headless.sh` runs any example under `xvfb-run` with llvmpipe and writes a PNG; README with the exact setup (apt packages, env vars). Records build time and target size. Plan names the pins and licences. | Done |
| P953: SQL grid | Example `grid`: virtualised grid of 100k and 1M rows, fixed header, resizable columns, cell selection and copy, editable cell with multi-line paste, null display. Rows come from a synthetic source and from a small Go sidecar endpoint serving one query's pages as JSON (backend stays Go; reuse the existing page builders, no second implementation). Screenshots at 3 scroll positions. Notes every gap against `SlickGrid` behaviour in `apps/kira-space/frontend/src/studio/views/grid/slick/`. | Done |
| P954: Text editor | Example `editor`: open a SQL file (and a 5 MB file) with tree-sitter highlighting, selection, multi-cursor if the library gives it, undo, find, clipboard, side-by-side diff view with one inline widget standing in for blame. Notes every gap against the Monaco use in `packages/workbench/src/editor/` and `useDiffEditor`. Screenshots. | Done |
| P955: Look and one test | Style both examples like the current app (tokens, spacing, Inter) and compare screenshots with the same screens from the current web app (Playwright). Drive one scenario through a small automation hook (or `accesskit` if usable) and write the translated spec beside the Playwright one. | Done |
| P956: Findings | `docs/v0.4.6/plans/gpui-findings.md`: what worked, feature gaps per area, lines reused against written, licences per crate, software-render screenshots, what needs real hardware and the exact commands for the owner to run, a go or no-go recommendation with the cost of the rest of the rewrite. Chapter stays open after this phase. | Done |
| P957: Spikes and gate | Plan M1 (section 5.2): in-process host, terminal, git graph, macOS CI build, global shortcut, stdio latency, Mermaid renderer. Go/no-go per spike with fallback. | Done |
| P958: Workspace, sidecar, types | Plan M2 (5.3): `apps/kira-space-gpui/` workspace with all dependencies, Go sidecar over stdio behind a `Backend` trait, generated wire types, guards. Rust guards of the review strategy, section 4. `kira-backend` reviewed. | Done |
| P959: Specs on both drivers | Plan M3 (5.4): driver-neutral fixtures, web and GPUI adapters, codemod, per-directory conversion. Heavy batch H1. Harness review, conversion compare, blank-app run, spec lock after H1. | Done |
| P960: Core and shared widgets | Plan M4 (5.5). Full review before the freeze. | Done |
| P961: Wave 1 | Plan M5 (5.6): heavy widgets, shell, board. Heavy batch H2. Rolling packet review; no important finding open at the heavy batch. | Done |
| P962: Wave 2 | Plan M6 (5.7): all other screens. Heavy batch H3. Rolling packet review; no important finding open at the heavy batch. | Done |
| P963: Wire correctness | UI and Go backend mismatches fail loudly, backend stays Go: (1) wire fields Go always sends are required in Rust, no silent default; (2) Go rejects unknown request fields, at least in tests and dev builds; (3) a check fails on any method or event without a recorded value in each direction. Fix every mismatch these find. Rolling packet review; no important finding open at phase end. | Done |
| P964: Windows and system integration | Plan M7 (5.8). Rolling packet review; no important finding open at phase end. | Done |
| P965 Part 1: Look and performance pass | Plan M8 (5.8). Owner, 2026-12-24: check every screen in depth for position, size and styling. Also compare full screenshots, web beside GPUI, of the complex screens (board and task panel, review window, data grid with filters, API request editor, git graph and diff), read by eye for elements no spec or dump covers; fix what differs. Owner, 2026-12-26 (replaces matching within 1 px): "the new app doesn't have to be pixel perfect but to mostly be like the old one". Pass: no clear visual difference, judged from side-by-side screenshots. Fix a missing or extra element, a different layout, cut or overlapping text, a wrong colour, font or icon. Fix spacing or size of about 4 px or more when cheap or repeated. Ignore 1-2 px shifts, engine rendering differences, gallery pages and comparer artefacts. The compare count is a pointer, not a gate. Result, 2026-12-26: states compared web beside GPUI and by eye, clear differences fixed (`plans/P965.md`, `plans/look-compare-fixes.md`); only drag has no picture; idle draws 0. `check:phase d25dfc35b4~1` green. `bench-gpui.sh` within limits: grid 456 px draw p50 8.5 and 8.8 ms, `editor-small` open 291 ms, growth 0 survivors, spread 0.34 % (`plans/P968-web-tests.md`). 5 MB split diff open: medians 7,966 ms (first solo run) and 6,326 ms (idle box, load1 about 1.3; runs 8,518, 6,300, 6,326) against 7,700; single runs spread 6.3 to 9.3 s, limit unchanged, no product change. Open: ui perf `review-files-scroll` p50 21 to 26 ms against 16 in every solo run (24.2 ms at load1 1.36; `P968-web-tests.md` recorded 9.2); analysis found nothing avoidable, limit unchanged (`docs/architecture/known-open-items.md`). | Done |
| P965 Part 2: Shared components and design tokens | Owner, 2026-12-25: "I want everything to be consistent and have as much reusable stuff as possible. If 80% of all pages can be reusable components would be ideal. And design tokens or primitives or whatever can be done in gpui." Guard first, then token scales and shared components in `kira-ui`, then each screen crate moves onto them. Component share of screens 48.7 % at start, at least 80 % at the end (`plans/P965-part2.md`). Runs before Part 1 closes: owner paused Part 1 look work on 2026-12-25 until guard and components land; functional work goes on. Owner, 2026-12-25 (replaces the 80 % figure and the per-crate floor): (1) at least 90 % of looks (colour, font, border, fill) come from shared parts; (2) no hand-typed sizes or colours in any screen; (3) every list, dialog and form screen is built from shared blocks, with shared behaviour and a check that rejects the hand-built form. Study of repeated screen patterns first; plan `plans/P965-share.md`. Goals checked on the tree 2026-12-26 (`be2bdf2fb6`), all three met: (1) shared looks 96.2 % of screen looks (2919 shared, 114 own), each screen crate 94.5 % or more; (2) typed px, const, step, number, colour, alpha, token, weight, shape and preset sites in screens: 0 (1 `override-let` restyle and 22 literals, none a size or colour); (3) hand-press, raw-list, library, form and overlay sites outside named exceptions: 0; 7 `failure_words` calls, the sanctioned form, held by the baseline. `check:phase acd69c8141` green on 2026-12-26, Rust stage included; its `terminal.spec.ts` "50 MB of output" read gaps of 86 and 79 ms against 100 ms. Open: that spec fails intermittently. Run alone at load about 1, the first of its two output runs read 101 to 181 ms in failing runs. It failed 11 of 14 such runs, and 4 of 11 with `06e9f7670d` (cell width, cursor blink) reverted (up to 172 ms), so that commit is not the sole cause, though it may add to it; small samples. Blink off (6 of 12 failed) and whole-pixel cell width (8 of 12, at higher load) did not clear it. In one traced run a 102 ms stall ended before the app processed the first Enter, before any output; terminal paint, snapshot and parse stayed near 11 ms or less, test host draws 5 to 15 ms. A later profile found no product defect: software GPU (lavapipe), dev build, a cold Mesa shader cache per test home, and the harness timing its own redraw. The specs now keep one Mesa cache under the cargo target directory (`specs/desktop.ts`). Test alone, interleaved, load 1.5 to 2.8: 1 of 10 passed without it, 6 of 10 with it (failing gaps 119 to 131 ms). Unpaired, warm cache: 8 of 13 at load 1.9 to 3.7, against 1 of 13 at load 3 to 5.5 before. Fixed 2026-12-26, decided under the owner's delegation (`plans/open-items.md` section A). Cause 1: the test host's own reply draw fell inside the gap (one failing 106 ms gap held a 38 ms reply draw); the gap now leaves replies out. 6 of 7 then passed alone at load 1.1 to 4.6. Cause 2: a software GPU holds the main thread in the frame's submit (`libvulkan_lvp`, 45 ms of a 72 ms gap, by `perf`), and waits for a CPU under load. So only when gpui reports a software GPU the limit is 150 ms; a real GPU keeps 100 ms. Main thread CPU in one gap (`maxBusyMs`) keeps 100 ms everywhere. Temporary stalls were caught: 120 ms spin (busy 142 ms), 180 ms sleep (gap 225 ms). A blocking, idle stall of 100 to 150 ms is not caught on a software GPU. After the change, 12 of 12 passed alone at load 2.4 to 5.0 (largest gap 138 ms, busy 58 ms). Result, 2026-12-26: `check:phase 5ffc0e54ad` green on `f76a0ab3a8`, Go and Rust tests and the 18 real-window specs included. | Done |
| P966: Parity | Plan M9 (5.8): pending list to zero. Heavy batch H4. Review of sampled packets. Owner, 2026-12-25: proof screenshots are drawn from the step data into PNG in the background (no window capture, no test-only GPUI feature); Copy all and Save keep working. Plan in `plans/P966-proof-images.md`. Owner, 2026-12-26: "The next occurence and select occurence drop." and "Move copy delete lines drop to i don t meed those". The GPUI editor has no Add Next Occurrence, Select All Occurrences, Move Line, Copy Line or Delete Line command, a deliberate difference from the web editor, not a pending item. H4 GPUI half, 2026-12-26: full UI suite on `7084ae73dd`, 2790 of 2790 passed (22.4 min; pending cases left out). The earlier run on `f7b62f7982` was 2787 of 2789: a pane's submit chord took Mod+Enter from a dialog (fixed), and `console-large-result` missed its frame budget under load, passing alone. Delete Line spec step now types the line away on GPUI. H4 on one tree, `24daf92f58`, 2026-12-26 to 27 (UTC): web `ui`, `ui-clipboard`, `ui-heap` 2807 passed, 1 skipped, 0 failed (`--trace off`, 49.9 min); phone set (`mobile-ios`, `mobile-insecure`) 122 passed; `ipc-frontend` 7 passed; `ui-timing` 13 passed; GPUI full UI suite 2790 of 2790 passed (23.8 min). The first GPUI run on that commit was 2789 of 2790: `studio/slick-grid.spec.ts:728` (select-all) read a 161 ms frame gap against 150 ms under load; alone at low load it passed 10 of 10 (largest gap 112 ms), limit unchanged. The full GPUI run before it, on `4a75fb8eb3`, was 2789 of 2790: `ade-v2-review.spec.ts:437` failed, also 10 of 10 alone, because `f4f24abbea` recorded the muted colour for a diff line number that the add mark or a comment tint paints over (fixed in `24daf92f58`, with its look dump). The counts do not cover commits merged after `24daf92f58`. Pending list empty (`gpui-pending.json`); parity review findings closed (`plans/P968-gate-audit.md`). | Done |
| P967: Package and updater | Plan M10 (5.8): packaging and updater, owner Mac check. Packets A to D landed, packaging by `cargo-packager` 0.11.8 (`plans/P967.md`, `plans/P967-packager.md`). `check:phase 50daa63939` green on 2026-12-26; before the green run, the `terminal.spec.ts` "50 MB of output" 100 ms gap limit failed intermittently (P965 Part 2), limit unchanged. Result: closed as not checked on a Mac (the owner's Mac list is not waited for; `docs/architecture/known-open-items.md`); `release.yml` not run, the owner's GitHub checks come before the PR. | Done |
| P968: Remove the old desktop UI | Plan M11 (5.1, 5.8): desktop Vue/TS, Wails, web driver; phone keep set green. Also drop `verify-packaging.sh` S6 to S8, which read the Wails and Vue sources. Heavy batch H5. | Done |
| P969 Part 1: CI that can land with the old UI | Owner request 2026-12-24, overrides the plan's "No CI" for the PR. CI for the new UI: Rust checks (format, crate rules, cargo-shear, clippy, tests, generated wire code), the GPUI UI specs, macOS app build; review what `pr.yml` runs after the old UI's removal. Every check removed from the commit and push hooks ends up in CI: list and current coverage in `plans/P969-ci-checks.md`. Part 1 per `plans/P969-plan.md`. | Done |
| P969 Part 2: CI after the old UI is removed | Final job shapes and the committed GPUI look baseline, after P968 packet E (`plans/P969-plan.md`). | Done |
| P970: Docs, primitives, guards | Plan M12 (5.8). | Done |
| P971: Code review and fixes | Plan M13 (5.8): one delta round. Heavy batch H6. No close phase. Owner, 2026-12-25: also one duplication-only review of the whole GPUI app (not only the delta), after the screen migrations: find things that do the same job twice, not only copied code (different implementations of one idea, parallel helpers, widgets or state handling); merge each into one shared owner with its `primitives.md` row, and a guard where a pattern can express it. | Done |
| P972: Agent restrictions without SQL parsers | Owner, 2026-12-26: "Perfect then add this as a phase but at the end of the chapter". Table restrictions and data masking stay for Postgres, MySQL, MariaDB, SQLite, ClickHouse and MongoDB; restrictions and masks apply to browse mode only, and query modes follow their allow, ask or deny setting; MongoDB gets browse mode and document field masking; all four SQL parser libraries go, with the macOS unsigned-executable-memory entitlement if nothing else needs it; Redis, S3, Kafka and SQS lose masking, and an affected connection has MCP turned off with a notice. Decision and facts: `plans/P972-findings.md`. Own Opus plan first; own code review and fixes after, since P971 runs before it. | Done |
| P973: Fixes from the owner's Mac trial | Owner, 2026-12-27. "Agent last said" trimmed to 3 lines; Operations panel newest first; no word highlight in an editor before the user clicks in it; scrolling keeps to one axis per gesture, scroll velocity investigated; macOS text less heavy; keychain access (master key, DataGrip import) moves from the backend to the app, so prompts name Kira Space, with the existing key kept. The move is on hold, pending the owner's decision; only the master key read after the backend's hello is built, so a slow answer to the prompt no longer fails the launch. Plan: `plans/P973.md`. | Done |
| P974: Popups close after their one action | Owner, 2026-12-27: in the task details, clicking a session should close the popup and does not; look for every place where a dialog or popup can only do one action, and move on once it is done. A pick, opened link or jump closes its popup; forms, multi-selects and popups with several actions stay open. Audit of every popup, shared fix in `picker_popover`, specs. Starts after P973. Plan: `plans/P974.md`. | Done |
| P975: Library patches as patch files | Owner, 2026-12-27: keep every patch to `gpui-base` and `gpui-component`, cosmetic ones included, but as patch files only. The full copies in `apps/kira-space-gpui/vendor/` leave the repo; a pinned script downloads the published 1.1.0 crates, checks their SHA-256 and applies the patches before cargo resolves. No behaviour or look change, no baseline update: the expanded sources equal the tracked ones byte for byte. Starts after P973 and P974, whose vendor edits become patches too. Plan: `plans/P975.md`. | Done |
| P976: Popovers close on a press anywhere outside | Found in P974 (its plan, section 10): a `point_popover` backdrop covers only its host's box, so the host indicator and Sessions popovers stay open on a press elsewhere; running operations is built the same way, unprobed. Fixed at the shared owner: the backdrop covers the window and lets the press through, and a second click on the trigger still closes. Popovers that hold a draft (forms, multi-selects) keep today's reach; pickers behave as P974 left them. Specs. Independent of P975. Plan: `plans/P976.md`. | Done |
| P977: Real Rust duplicates get one owner | Owner, on the duplicates script: "look into them and fix all that are real duplications". Rust only. All 101 groups of the script were read: 15 are real, 86 are false alarms, and each has a verdict in the plan. The 15 make 14 merges: irreversible confirm text, menu entries, local engine errors, copy buttons with a word, trimmed parts, grid row and value, find over key-value rows, document row menu, leaving a draft, file cell, number field, named value chip, editor face, approval target. Each gets one owner, a primitives row where the seam is shared, and a guard where a pattern can express it. Wrappers that only forward go. No behaviour or look change. No baseline raised: file cell and number field each land with one repeated look removed in the same crate. Two streams. Plan: `plans/P977.md`. | Done |

## Results

### P952: GPUI harness (Done)

`poc/gpui/` cargo workspace (`members = ["harness", "examples/*"]`), pins `gpui` and `gpui_platform` `=0.3.0`, `gpui-component` and `gpui-kit-assets` `=1.1.0` (all Apache-2.0), toolchain 1.100.1 in `rust-toolchain.toml` (1.97 cannot build `gpui-macros` 0.3.0), `Cargo.lock` committed (744 crates). Harness reads colours, sizes and radii by name from `packages/theme/src/tokens.css`. `scripts/run-headless.sh <example>` runs under `xvfb-run` on llvmpipe, fails unless the driver is llvmpipe, writes a PNG under `shots/`; the `hello` example renders at 2048x1280 (verified by opening it). `cargo fmt --check` and `clippy -D warnings` clean. Cold build 10 min 18 s with dependencies at `opt-level = 1`, target 1.9 GB, rebuild 2 to 4 s. README and a `docs/DEV_ENVIRONMENT.md` section carry the setup. No repo check changed; no baseline raised.

### P953: SQL grid (Done)

Example `poc/gpui/examples/grid` plus Go sidecar `apps/kira-space/cmd/gridsidecar` (serves `/read` and `/count` through
`adapterhost.Dispatcher`, read-only). 1M rows scroll with constant frame cost: draw p50 9 to 16 ms for 100k and 1M
under llvmpipe, 178 cells per frame, RSS 218 MiB, both row counts within 1 ms. Sidecar pages arrive in 1 to 6 ms.
`--check` passes 5 scripted steps (TSV copy, quoted paste, multi-line paste in the editor, NULL kept, last row visible).
Screenshots read: top, middle, bottom, selection, editor, sidecar. Gaps per behaviour in
`poc/gpui/examples/grid/README.md`: no drag auto-scroll, no sort, filter, foreign keys, context menu, CSV, JSON or INSERT
copy, no staged inserts; `f32` scroll offset gives 2 px steps past row 599,000; mouse, key and resize input not tried
(no input tool here). Real RAM, CPU and frame times need the owner's machine, commands in the README.

### P954: Text editor (Done)

`poc/gpui/examples/editor/` (README beside it has flags, the ten shots, numbers and owner commands). `gpui-component` `Editor` with tree-sitter SQL, `Diff` fed by a `similar` unified patch, `InlayHint` as blame stand-in, key script through `Window::dispatch_keystroke`. All ten shots (`shots/editor-*.png`, `driver=llvmpipe`) opened and read; undo, redo, paste, multi-cursor, find, readonly and problem count confirmed by printed state. `CASE` colours here (plan expected plain). Selections and carets paint only in an active window: `run-headless.sh` gained `WM=openbox` (own commit). Diff needs a patch: nothing builds one from two texts in the library. Not tested: column selection, Cut, `replace_all`, regex, Mongo and Redis grammars, find in diff, many annotations, accessibility, hover, real GPU.

Numbers (llvmpipe, 4 cores, debug, about 200 ms of each is window start-up):

| Text | Wrap | state | highlighted | pure parse | RSS |
|---|---|---|---|---|---|
| `0001_seed.sql`, 13 KB, 332 lines | on | 213 ms | 467 ms | 3 ms | 221 MB |
| same | off | 239 ms | 405 ms | | 200 MB |
| seed repeated to 5 MB, 130,476 lines | on | 200 ms | 1,752 ms | 751 ms | 380 MB |
| same | off | 255 ms | 1,746 ms | | 364 MB |
| `orders.sql` repeated to 5 MB, 177,422 lines | on | 234 ms | 2,490 ms | 1,675 ms | 471 MB |

- Wrap made no measurable difference for these texts (no long lines).
- 5 MB seed, scripted: `ctrl-end` 6.9 ms, one typed character 0.6 ms, undo 0.4 ms. Find `table`: first key (275,100
  matches) 46 ms, later keys 30 to 48 ms each, 11,790 matches at the end. RSS 402 MB after.
- 5 MB diff (`orders.sql` against `orders-next.sql`, both repeated to 5 MB, changes in every repeat): patch built and
  parsed on a background thread in 6.4 s split, 7.6 s unified. The window stayed up meanwhile ("Comparing"). The time
  excludes `DiffState` set-up and the first render of the result: not measured. RSS 369 MB.
- Not measured: scroll smoothness, typing lag on a GPU, CPU at idle, macOS.

- 5 MB seed, scripted: `ctrl-end` 6.9 ms, typed character 0.6 ms, undo 0.4 ms; find `table` 30 to 48 ms per key, 11,790 matches.
- 5 MB diff, split 6.4 s, unified 7.6 s, on a background thread, RSS 369 MB; excludes `DiffState` set-up and first render.

Gap table:

| Behaviour | Monaco today | Library | PoC result | Gap | Cost |
|---|---|---|---|---|---|
| Selection, column selection | yes | yes | Keyboard selection across lines works (`52..110`, drawn). Column selection: not tested | none expected | - |
| Multi-cursor above and below | yes | yes, other keys | `shift-alt-down` twice gives 3 cursors, `abc` adds 9 bytes, one `ctrl-z` removes all and keeps 3 carets. `shift-alt-up`: not tested | keys | S |
| Add next occurrence (Ctrl+D) | yes | no binding | `ctrl-d` not handled, selection unchanged | build on `add_selection` | S |
| Comment toggle, move line | yes | no binding | `ctrl-/` and `alt-up` not handled | build | S |
| Undo, redo | yes | yes, 1,000 steps | Undo works. `ctrl-shift-z` works after one `bind_keys` line; `ctrl-y` works by default. Step limit not tested | `ctrl-shift-z` binding | S |
| Undoable external replace | `replaceAsUndoableEdit` | `replace_all` | Not tested | none expected | - |
| Find, replace | yes, regex | yes, case and word | Find works: `2/8`, matches shaded, 11,790 matches on 5 MB in under 50 ms per key. Replace row appears; no replace was run. No regex toggle | no regex | M |
| Clipboard | yes | yes | Copy then paste inside the process works (+51 bytes, line duplicated). Cut and between processes: not tested | none expected | - |
| `SHORTCUTS` chords | `addCommand` | `KeyBinding` and actions | Not tested; the `Redo` binding shows the mechanism | map the registry | S |
| SQL highlighting | Monarch | tree-sitter | Keywords, strings, numbers, comments, functions, parameters and `CASE` colour from app tokens. Columns take the name colour, so they match identifiers: no distinction from tables. Broken statement tolerated. One generic dialect | capture renames, one generic dialect | M |
| Mongo, Redis languages | own tokenizers | no grammar | Not tested | write or drop | L |
| Other languages | JSON, XML, YAML, Markdown, JS | a feature per grammar | Not tested | not tested | S |
| Readonly | yes | yes | Typing rejected, select all and copy work | none | - |
| Problem markers | markers | `Diagnostic` | Squiggle drawn; count stays 1 across typing because the example pushes again on each change. Hover message: not tested | push again after each edit | S |
| Completion, hover | providers | providers | not built | port sources | M |
| Overflow widgets | container element | drawn in window layer | Find panel and diff annotation draw inside the window; popups outside the window: not tested | none expected | - |
| Inline blame | injected text on cursor line | `InlayHint` | Muted text after a fixed line, not editable. Follow-the-cursor, hover and menu: not built | no cursor refetch, menu or hover on it | M |
| Reveal in graph menu | action in editor menu | own context menu builder | not built | wire action | S |
| Side-by-side and inline diff | yes | yes | Both work from two texts through a unified patch; word emphasis; syntax colours | patch bridge, own thread | S |
| Fold unchanged | yes | yes | `6` and `17 unchanged lines` rows | none expected | - |
| Blame inside diff | end of line | block beneath line | Block under the modified line, other pane padded; folded line anchors stay hidden (plan finding, not rerun) | no end-of-line slot | M |
| Find inside diff | yes | not seen | Not tested | build | M |
| Review threads | view zones | `DiffAnnotation` | Same mechanism as the blame block, one annotation; many, resize, height cap: not tested | resize and height cap | S |
| 5 MB open | chunked fill | whole text | Opens in 0.2 s, colours after 1.7 to 2.5 s (software, debug), 364 to 471 MB. Lines over 10,000 bytes lose colour (plan, source) | fill from numbers | - |
| Accessibility | yes | text up to 1 MB | Not tested | | - |

### P955: Look and one test (Done)

Both examples are styled from the app's tokens and measured against the same screens of the web app (window 1024x640, scale 2, JetBrains Mono, same data). `apps/kira-space/tests/screenshots/gpui-reference.shot.ts` (project `screenshots`, kept out of default runs) writes the web images, metrics and the served pages the grid reads (`poc/gpui/examples/grid/testdata/`). `poc/gpui/specs/compare.ts` measures GPUI through the hook (grid) and from pixels (console, same function on both images) and writes `shots/compare/{compare.md,gpui-metrics.json,side-*.png}`. 613 values: 601 equal within 1 px (colours and font sizes exactly), 12 accepted with a reason, 0 differ. Every `side-*.png`, the refreshed grid and editor shots and the web images were opened and read. The table is in `poc/gpui/README.md`. Changes that closed real differences: per-type cell colours, gutter and header background, `PK` badge, cell padding and 1.5 line height, header +1 px line, cell editor 18 px box, editor line numbers in `fg-muted` with the app's gutter gap and offset, no ligatures, no fold icons, numbers in the number colour (the `@string` capture also took them). Remaining differences (README): sort arrows and the room they take, scrollbars, caret and selection in the cell editor without a window manager, Monaco `vs-dark` defaults the app theme leaves alone, text antialiasing. Pixel counts at 10% fuzz are 2 to 4% of the image and no parity measure.

Hook: `harness/src/hook.rs`, JSON lines on stdin and stdout, on with `KIRA_POC_HOOK=1`, real mouse and key events through `Window::dispatch_event` and `dispatch_keystroke`; `scripts/run-headless.sh --serve` runs it under Xvfb. `poc/gpui/specs/{driver,grid-copy.spec}.ts` translate the keyboard half of `grid-copy-menu.spec.ts:180` (gutter click and Shift click, cell range, single cell, clipboard after Ctrl+C) plus a typed-edit test; `bun test poc/gpui/specs` passed three runs in a row headless (llvmpipe checked by the driver, about 6 s). The spec was seen to fail: `copy` limited to the first selected row gave `Expected length: 2, Received length: 1`; reverted. Input is real: the spec calls nothing from the grid. Not covered: X event decoding, pointer grabs, IME, window focus, the context-menu lines (no menu in the example). `accesskit`: its tree can be read with a bus but cannot click, press keys or read a clipboard, so the in-app hook was used. The hook found one real defect: Enter reached the cell editor as `"\n"` after the action and was committed with the value; the grid now strips it.

Findings for the app and the capture seam: the web console takes Monaco `vs-dark` defaults the app theme does not override (function names `#ff00ff`, brackets `#ffd700`, operators and `join`/`in` `#778899`, active line number `#c6c6c6`); GPUI keeps the app's tokens there. The capture seam installs fonts that the appearance setting then overrides inline; the reference snapshots the settings with `fontFamily` JetBrains Mono. The seam has no data-grid font fixture. Pasting indented SQL into Monaco auto-indents, so the reference types non-indented text. REAL values such as `1.249995e+06` still lose their start in the sidecar `amount` column (width and alignment, not style).

Deviations: `KIRA_POC_NO_HOVER` (Xvfb paints the table hover row at the window centre; an X pointer warp did not move it); new `KIRA_POC_WINDOW`; the header is 1 px taller than the library default so its line meets the cell lines; the grid-sidecar shots are not refreshed. Row left Open for the owner.

### P956: Findings (Done)

[`plans/gpui-findings.md`](plans/gpui-findings.md): twelve sections, every number labelled (measured, counted, source, estimate, not tested). Verdict: no-go on the full rewrite now, not a dead end; the owner's next step is the macOS commands in section 9, no new code. No new measurement contradicted the planned recommendation.

New release build numbers (`grid`, 4 cores, Cargo release defaults): cold 8 min 29 s real (31 min 20 s user), target dir 2.0 GB, binary 55,211,744 B (40,076,696 B stripped), no-op 0.5 s, rebuild after one `grid.rs` touch 9.6, 10.5 and 10.3 s, after one `harness` touch 11.5, 11.7 and 12.5 s, release `--check` `0 failed`, target dir 681 MiB under `gzip -1`.

Corrected counts: 429 UI specs (not 244); 752 crates in `cargo metadata` (753 in the lock with the `bench` feature; not 744); grid gap rows 39, of which 9 library, 5 mixed, 17 own, 8 missing after P955 closed key badges and type colours. READMEs corrected for these. Column against identifier colour is not a parity gap: the app has one name colour too.

Deviations: report is 406 lines, over the 350 aim (appendix and tables); the planner's 5,674 inserted lines recounted as 5,150 (34 files) and the Monaco file counts as 38 mentions and 12 imports, so the report uses those; `ryu` (Apache-2.0 OR BSL-1.0) added to the licence flags; crates.io dates and Zed licences are the planner's reading of 2026-12-22, not re-read. Row left Open for the orchestrator.

### P957: Spikes and gate (Done)

[`plans/P957-results.md`](plans/P957-results.md): one verdict per spike, with evidence. No spike is no-go; the migration goes on.

| Spike | Verdict | Numbers and limits |
|---|---|---|
| S1 in-process host | go | copy spec green, parity 29 states, median 87 ms per test (start excluded), 128 ms (included), limit 300 ms |
| S1 pictures | fallback | 4.385 % of pixels differ by over 8 (limit 0.5 %), from text antialiasing; visual specs run under Xvfb |
| S1 facade | go | two web scenarios run on GPUI, now shared in `tests/ui/studio/support/gutterScenarios.ts`; shim covers reads only |
| S2 stdio | go | empty call p95 0.18 ms idle, 1.07 ms during bulk, limit 2 ms |
| S3 terminal | go | checks 1 to 8 pass; 50 MB largest gap 31 to 78 ms, limit 100 ms |
| S4 Mermaid (`merman` 0.13.1) | go | 5 diagram types plus journey in 2 themes |
| S5 graph | go | 50,000 rows, worst median draw p50 5.66 ms, limit 16 ms |
| S6 windows and shortcut | go on X11; macOS not run | 7 specs pass, shortcut fires once; macOS registration not run, owner decision |
| S7 macOS | go for run 1 only | run 51132328465 on `25a01f7d5`: `hello`, `grid`, `editor` build, start, draw; nothing later run, owner decision |

- stdio passes its 2 ms gate only on a quiet machine: median p95 during bulk was 3.18 ms at load 4.4 to 4.6 (over), 1.96
  and 1.07 ms on quieter sets. Socket-pair fallback not built.
- Inter and JetBrains Mono must be bundled with the app: the Mac runner had neither.
- Run 2 (51148416213) was cancelled during its build step. Terminal, Mermaid, graph, windows, global shortcut and test
  host were never built on macOS. The workflow and smoke script are removed.
- Not proven: OS window focus after a popup closes (Xvfb has no window manager); real Apple hardware.
- Real-terminal gaps: box glyphs overshoot the cell, uneven glyph spacing, no cursor blink, OSC 52 or IME.
- Combined tree on Linux: fmt, clippy, build and all spike specs pass; `specs/compare.ts` 613 values, 601 ok, 12 accepted,
  0 differ. Timings not rerun.

Row Done. Chapter stays open.

### P958: Workspace, sidecar, types (Done)

[`plans/P958-results.md`](plans/P958-results.md): what landed, every gate line, what was not run.

- Go sidecar `kira-backend`, wire generator, `kira-wire`, `kira-backend` client and guards are landed. The Wails app
  runs on the same composition; its flow packages and 88 UI specs pass.
- 305 contract files decode (`none` rows: 55, the committed maximum), 8 golden frames are equal, one call into each of
  the 60 services answers, both streams decode, the phone page is served.
- Empty call p95 stays under 2 ms with one bulk result in flight (0.7 ms). With four 1 MiB file reads in flight on this
  4-core box it is 5.6 to 6.1 ms, over the limit.
- Phone page test serves over loopback through a test build tag: this box has no private network.

- Review found 4 important, 8 minor and 2 nit findings; all are fixed. The limit for four bulk results in flight is
  open: `docs/architecture/known-open-items.md`.

### P959: Specs on both drivers (Done)

- All 429 spec files speak the driver-neutral surface; none imports `@playwright/test`. N28 has no allow list. The
  transitional surface, `examples/testhost`, `specs/facade` and `scripts/spec-conversion` are gone. `kira-testhost`,
  `kira-ui` marks, the TypeScript GPUI driver and the call matcher are landed.
- Web: 2,522 passed, 22 reds that are red on macOS before this phase too (`docs/DEV_ENVIRONMENT.md`), 5 flaky only at
  8 workers, 1 skipped. Driver contract 42 of 42 on web and on GPUI. Driver time per test: median 87 ms.
- Blank run: 19 passes, each with a written reason (`docs/architecture/gpui-testing.md`).
- First pending list: 2,347 of 2,392 tests (2,182 `not built: app`, 156 other `not built` views, 9 `timezoneId` and
  `locale`); 45 pass. The 4 grid copy specs wait on the `app` view. Spec lock: 898 files.
- `gpui-component` 1.1.0 is vendored with one patch (table leak); the two darwin-only build-time licence reviews
  (`sharp-libvips`, `lightningcss`) are baselined; the sidecar integration tests run on Linux only.

### P960: Core and shared widgets (Done)

Built under `apps/kira-space-gpui/crates/`: `kira-query`, `kira-core`, `kira-ui`, `kira-i18n`, `kira-css`, `kira-app`, `kira-gallery`.
Early review round and closing review fixed (closing: 0 critical, 10 important, each read once more and closed).
`kira-ui`, `kira-core` and `kira-query` are frozen.

Wave gate green: rust-check, `lint:all`, `lint:dup`, typecheck, `lint:rules`. Widget and driver-contract specs: web 142/142,
GPUI 139/142.

Carried to P961 and later:

- 3 GPUI widget specs fail: textarea multi-line text (harness guard `text no mark records`), Space flips a focused checkbox
  (host has no `Focus` command), splitter divider focusable (needs `gpui-base` patch or replacement handle).
- Minor: keyboard highlight does not scroll into view in a long menu. Read-only `NumberInput` loses its accessibility label.
  Splitter draws one extra frame on first mount.
- Repo workspace closing (`repos.follow`) and tab rail colour and badge hooks have no production caller yet.
- No clean quit route on Linux: closing the last window minimises it, and no quit key or menu exists.
- W items in `plans/P960.md` "Left for later phases".

### P961: Wave 1 (Done)

Built, reviewed, gated on Linux.
H2: GPUI suite 783 passed, 1,733 pending (2,516). Look compare grid and console: 613 values, 0 differ. Close flush with the real
app: a module change was written by the close press alone. Grid draw p50 at 1,000,000 rows 8 to 13 ms (P953: 10 to 16 ms).
Fixed in H2: most icons drew blank (default asset bundle, unmapped codicon names); square icon buttons drew their labels.
P964 ran the 22 WebKit failures: 21 pass; the rest is web only (`plans/P964.md`, packet E). Restart with unsaved edits passes on
a real window (`specs/shell.spec.ts`).

Closed since `plans/P961-red.md`: D-11 fixed (graph built off the UI thread from 5,000 rows). Graph and terminal speed recorded
by P965 Part 1 (`plans/P965.md`). Other screens' look compare is P965 Part 1's, Mac checks are P967's.

Phase check from `bca85ca9` green on Linux (below).

### P962: Wave 2 (Done)

All slices landed. Review findings O-1 (critical), O-3, O-4, O-6 and O-7 are fixed in code. O-1 has no UI spec case. The task
title bar `padding-left` check is answered. Close pass: the important findings of the `review-P962-*` files are fixed in
code (checked by reading), and `requests-P962.md` is checked entry by entry (its "Phase close check" section).

H3 was red (`plans/P962-red.md`). The later full GPUI run on `b85b507cbb` passed 2,628 of 2,629; the failure is fixed in
`67b761cdca`. H3's web driver, look compare and bench parts are not re-run.

Phase check from `bca85ca9` green on Linux on `8e91bcb3f3` plus the three fixes below, both real-window spec files
included. Commits after `8e91bcb3f3` are not covered. The full GPUI suite is not re-run since `b85b507cbb`.

Fixed by the gate:

- A tab dragged back to an open window froze its terminal when the target adopted it before the source let go. The
  windows share one terminal store, so the source forgot the adopted session.
- `TestWorktreePrepareConcurrent` answered the ask before the second call had to be planned.
- `lint:dead`: one unused `fixtures.ts` re-export.

Two timed checks failed only with other builds running, and pass without: the sidecar empty-call latency (p95 2.1 ms of
2 ms; 0.3 ms alone) and the 50 MB terminal frame gap (103 to 133 ms of 100 ms; 43 and 47 ms in the green run).

### P963: Wire correctness (Done)

The three clauses are in: required generated fields, strict request decode on every sidecar lane, recorded value per method and
event. Review findings fixed. A refused event now fails the gRPC call it names and re-reads git state. Both hand checks are
recorded (`plans/P963-wire-status.md`). `primitives.md` rows and the re-record command in `docs/DEV_ENVIRONMENT.md` are added.
UI specs that fail without the wire change too are P966's.

Phase check from `bca85ca9` green on Linux (below).

### Phase check and GPUI suite for P961 to P963

Phase check from `bca85ca9` green on Linux on `ff56fc2fad`: rule checks, lint, duplication, Go tests, real-window specs (17),
clippy, Rust tests and generated wire code. Commits after `ff56fc2fad` are not covered by it.

Latest full GPUI run, on `b85b507cbb` (2026-12-26): 2,628 of 2,629 passed; the 2 pending cases are left out. The one
failure was real and is fixed (`67b761cdca`).

### P964: Windows and system integration (Done)

Real OS windows, OS messages from shell to Go (notification click, opened files, wake, reopen), application menu, global
shortcut, and backend restart after a crash. Plan and Mac list: `plans/P964.md`. All packets landed. No important review
finding open.

Phase check from `27eba6f40e` green on Linux, on tree `d8e34c4b2c` plus gallery entries for ten unlisted widgets. It
includes the 17 shell and terminal specs on a real window. `specs/windows.spec.ts` also passes (8).
`latency::an_empty_call_stays_quick_beside_bulk_results` fails beside other load and passes with nothing else building.

Not proven here: `macos.rs` has no macOS compile or run yet, and the 14-item Mac list is P967's. The two web-only WebKit
rows are P966's.

### P965 Part 1: Look and performance pass (Done)

Result: screens compared web beside GPUI and by eye, clear differences fixed (`plans/P965.md`,
`plans/look-compare-fixes.md`); performance within limits except `review-files-scroll`
(`docs/architecture/known-open-items.md`). Detail in the row.

### P965 Part 2: Shared components and design tokens (Done)

Result: all three owner goals met: 96.2 % of screen looks shared, no typed size or colour in a screen, no hand-built
list, dialog or form. `check:phase 5ffc0e54ad` green, the intermittent 50 MB terminal gap fixed. Detail in the row.

### P966: Parity (Done)

Result: pending list empty, GPUI full UI suite 2790 of 2790, parity review findings closed. Detail in the row.

### P967: Package and updater (Done)

Result: packaging by `cargo-packager` and the updater landed. Closed without a signed build checked on a Mac and
without a `release.yml` run (`docs/architecture/known-open-items.md`).

### P968: Remove the old desktop UI (Done)

Result: the Vue desktop UI, Wails and the web driver are gone, built to `plans/P968.md`; rollback point
`24daf92f58`. The phone keep set is unchanged and green. H5: phone specs 122 of 122, GPUI UI specs 2790 of 2790,
real-window specs 40 of 40, look baseline 195 states with 0 differ, unit specs 709, `rust-check` 533 tests, Go suite
164 packages ok and one (`conventiontest`) fixed and rerun. The open point was an unproven Mac bundle: the owner tried
the app on their Mac and the Mac check looks fine, and CI's `app (macOS)` job passed on `0dcf31c858`.

### P969 Part 1: CI that can land with the old UI (Done)

Result: N1 to N7 landed; only a real CI run is left, and none has proven any of it. N1: the separate-commit rule is
gone (`211e725537`); `conventions` is green against the merge base with `main`. `gpui-window` provides what
`real-docker`, `real-db` and `real-repo` specs need: `dbus-daemon`, the server and bash images pulled through the
mirror before the specs run, their Go programs prebuilt. Every check the git hooks no longer run has a job
(`plans/P969-ci-checks.md`). After the `cargo-packager` switch, `app (macOS)`, `app-stage (Linux)`, `release.yml` and
`cache-warm.yml` were read against the new scripts: they match; the two app jobs' time limits went up (90, 60 min).
Unproven until the PR runs: the `gtk` fix, macOS clippy findings, `cargo-packager` and the packaged start on a runner,
docker specs on a runner, disk and time limits; `release.yml` runs only at a release.

Not part of this row's writer work: the required-check list on GitHub, the owner's step before the PR.

### P969 Part 2: CI after the old UI is removed (Done)

Result: M1 to M6 of `plans/P969-plan.md` landed. `visual (Linux)` fails on a listed look state no spec drew, the test
host jobs share one cargo download cache, step names and the `pages.yml` shot key match the tree, and `PACKAGING.md`
§7 and `plans/P969-ci-checks.md` match the final jobs. No workflow names a missing `bun run` script, and every required
check name in §7 is a job name. Phase check from `62cf0a7d2b` green. Not proven by a CI run. Adding the new required
checks on GitHub is the owner's step before the PR (`plans/P969-plan.md` section 5).

### P970: Docs, primitives, guards (Done)

Result: `gpui-ui.md` describes the GPUI app, shared seams have `primitives.md` rows, a family without a baseline entry
fails `lint:dup`, and the docs state no Wails or Vue fact about the desktop app. Families `filter-match` and `base-name`
are at 0. The planned `library-tooltip` family was replaced by the `gpui-style` block kind `library`, which refuses
`gpui-component`'s tooltip too. Test host item T-2 closed; T-1 kept the rule, recorded in `known-open-items.md`. Phase
check from `62cf0a7d2b` green. Open for the owner: the proposed `CLAUDE.md` "Frontend" and "Tests" text
(`plans/P970.md` section 7) is not applied.

### P971: Code review and fixes (Done)

Result: one delta round (`plans/review-p971-wire.md`, `review-p971-delta2.md`, `review-p971-delta3.md`) and the
whole-app duplication review (`plans/review-p971-duplication-gpui.md`, 18 findings) are done, their findings fixed. H6
ran on `03382b529b`, 2026-12-27 (UTC), through `scripts/build-gate.sh`, and needed no code fix:

| Run | Command | Result |
| --- | --- | --- |
| Rust | `sh scripts/rust-check.sh` | 533 passed, 0 failed, 0 ignored; wire code current |
| GPUI tier A | `sh scripts/test-ui-gpui.sh` | 2792 of 2792, 9.2 min |
| GPUI tier B | `bun test ./apps/kira-space-gpui/specs` | 40 of 40 |
| Look compare | `bun run test:visual`, `compare.ts --baseline` | 163 of 163; 195 states, 0 differ, 0 dumps missing |
| Go, containers | `sh scripts/go-test-split.sh containers -count=1 -timeout 7m` | 14 packages ok, `KIRA_FLOW_DOCKER=require` |
| Go, rest | `sh scripts/go-test-split.sh rest -count=1 -timeout 7m -v` | 151 packages ok; 5277 passed, 0 failed, 25 skipped |
| Phone specs | `bun run test:ui:mobile` | 122 of 122 |

`check:phase 1791b1f56e^` green on `0e99d5b92e` (a `CLAUDE.md` change on top of the H6 tip). Not proven: darwin-only Go
tests and macOS code do not run on this box; the complete flow suite (`KIRA_FLOW_COMPLETE`) and the complete adapter
matrix (`KIRA_TEST_MATRIX`) are not part of H6; no CI run.

No close phase of its own: the chapter closes by hand after P977.

### P972: Agent restrictions without SQL parsers (Done)

Result: built to `plans/P972-plan.md`, review in `plans/review-p972.md`, its findings fixed. The four SQL parser
libraries and the macOS entitlement are gone, restrictions and masks cover browsing only, MongoDB browses with field
masking, and Redis, S3, Kafka and SQS connections with mask rules have MCP held. Close run, base `595d0bdc64^`:
`check:phase` green; `dbmcpflow`, `dbflow`, `ipcfixture` and the Postgres, MySQL family, SQLite, ClickHouse, MongoDB
and Redis adapter suites green with `KIRA_TEST_MATRIX=1 KIRA_FLOW_COMPLETE=1`; connection, MCP, config, automation,
skill, environment and secret specs green on WebKit and on GPUI. The real-window 50 MB terminal spec read 112 ms of
100 ms in one `check:phase` run and passed in the next (P965).

Fixed at close: review finding L4 has a UI spec; the web dialog hides masking for kinds without it and words MongoDB
rules as paths; the web config dialog submits with a checkbox focused. The held notice exists on GPUI only, so its
spec and `secret-reveal-late`'s password case carry `@desktop`. The whole web `ui` project did not run here.

Not checked: the signed macOS app without the entitlement (P967's Mac check); `test:claude:db`.

### P973: Fixes from the owner's Mac trial (Done)

Result: built to `plans/P973.md`. "Agent last said" holds 3 lines, hard newlines counted (`clamp_lines`, guard
`gpui-line-clamp`). Operations lists newest first with automation runs too. An editor marks no word or bracket until
the user acts in it. A trackpad gesture is held to its dominant axis; a clear move across it or a pause lets it pick
again. macOS stem thickening is off unless the user set `AppleFontSmoothing`. Scroll velocity: nothing in gpui or the
grid scales or drops a delta, so no code changed; on the Mac, measure with
`sh scripts/cargo.sh build --release --locked -p kira-bench`, then
`"$(sh scripts/cargo.sh target-dir)/release/kira-bench" grid --rows 1000000`.
The keychain move to the app is on hold, by the owner's plan to port the backend; only the master key read after the
backend's hello is built, so a slow answer to the prompt no longer fails the launch. The review's findings are fixed
(`plans/P973-review.md`). Text weight, the prompt and trackpad feel cannot be proven on Linux (plan section 10).
Open question for the owner: the phone's "last said" box still cuts at 2 lines.

### P974: Popups close after their one action (Done)

Result: built to `plans/P974.md`. A `picker_popover` closes on a pick by itself, and no host keeps its own close. The
task's session list, link card, sandbox popover and the branch popover's jumps close after their one action; forms,
multi-selects and popups with several actions stay open. The owner's case was the list reopening after a take over of a
resumed session. Reviewed with P973 (`plans/P973-review.md`): no finding against the row.

### P975: Library patches as patch files (Done)

Result: built to `plans/P975.md`. `apps/kira-space-gpui/vendor/` (520 files) left the repo; `patches/` holds 5 patches
for `gpui-base` and 19 for `gpui-component`, expanded by `scripts/patched-crates.sh` through `scripts/cargo.sh`.
`Cargo.lock` and every look baseline are unchanged by the move. Proof at the move commit `b74d60cb43`, `diff -r` of the
last tracked `vendor/` (old) against the expanded trees (new), digests cut from the paths:

```
== gpui-base
Only in new: .cargo_vcs_info.json
Only in new: Cargo.lock
Only in new: Cargo.toml.orig
Only in old: KIRA-PATCH.md
Only in new: README.md
Only in new: benches
Only in new/src/dock: fixtures
Only in new: tests
== gpui-component
Only in new: .cargo_vcs_info.json
Only in new: Cargo.lock
Only in new: Cargo.toml.orig
Only in old: KIRA-PATCH.md
Only in new: README.md
Only in new: tests
```

No file differs. A later commit (`793cb7beae`) rewords one comment in `gpui-base` `input/base/state.rs`.
Seeded failures, each with a message naming the fix: a flipped byte in a cached archive, a hand edit then `verify`, a
patch edited without `save`, a patch that does not apply, an empty cache with no network. Two checkouts with different
patch sets on one target dir each built their own. A fresh clone with empty `.tools/` fetched and expanded both crates
with no extra step; it still needs `bun install`, as before, for the icon sources `kira-ui` reads. The phase check
found `check-catalog.ts` walking `vendor/` and crashing on a tree being expanded; it now skips it. The macOS side of
the script is proven by CI's `app (macOS)` job on `0dcf31c858`.

### P976: Popovers close on a press anywhere outside (Done)

Result: built to `plans/P976.md`. A `point_popover` and a context menu close on a press anywhere in the window; a
popover's press also reaches what is under it. Popovers that hold a draft keep their host's box, and guard kind
`draft-popover` makes a popover with a form control say which it is. Sessions, host indicator, running operations,
partitions, stream calendar, saved queries and request variables stay closed on a second trigger click; running
operations now opens above its button. The three new outside-press specs of section 6 failed with the old backdrop.
The plan's specs and wave-gate specs: 199 of 201 on the first run, the two failures fixed and rerun; after the later
spec refactor the touched files passed. `check:phase 8d3f484b3a` green. Look baseline: 195 states, 0 differ.

Not probed: the new context menu specs against the old backdrop. A right or middle press outside closes them
too; a draft popover still closes only on a left press inside its host.

### P977: Real Rust duplicates get one owner (Done)

Result: built to `plans/P977.md`. All 14 merges have one owner. New guards: `gpui-irreversible`, `gpui-menu-entry`,
`gpui-engine-error`, `gpui-worded-copy`, `gpui-trimmed-parts`, `gpui-value-chip`, `gpui-editor-face`. No duplication
or look baseline raised. The phase check first failed because the gallery did not show `named_value_chip`; it does
now, and `check:phase 14b41568ee` is green. The plan's specs and the changed specs: 455 of 455. `specLock.ts` lost its
non-null assertions.

The duplicates script on a current index reports 146 groups, down from 160. One pair of the 14 still shows, in its
`calls` and `jaccard` sweeps: `ask_delete` in `browse.rs` and `delete` in `documents/edit.rs`. The shared sentence has
one owner; what is left is two delete questions with their own words and actions.

Last reviews: the findings on P973, P975, P976 and the CI fixes, and on P977, are all fixed (a quit during an
orchestrator restart offers the crashed session again, preconnect drains stderr through the shared reader, the 150 ms
select-all specs run alone, `mutate.rs` and `proof.rs` deleted). `check:phase bf20e841ac` green on the merged tree.
