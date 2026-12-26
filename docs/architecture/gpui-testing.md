# UI specs on GPUI

The UI specs speak one driver-neutral interface, `packages/workbench/src/testing/ui/driver/`. Web runs them in
Playwright's browser. GPUI runs them against `kira-testhost`: no browser, no window, no X server.

## Driver seam

| Item | Where |
|---|---|
| Surface types (`UiPage`, `UiLocator`, `UiExpect`, `UiMouse`, `UiKeyboard`, `UiClock`) | `surface.ts`, imported as `@workbench/testing/ui/driver/api` |
| `expect` for support files and scenarios | `driver/expect.ts` |
| `style`, `scroll`, `clipboard`, `settle`, `onWeb`, `webPage` | `driver/web.ts`; a second driver calls `registerDriver` |
| Call matcher contract | `driver/calls.ts` |
| Part names for what web marks with a class only | `driver/parts.ts` |

`api` resolves to `surface.ts`, so `bun run typecheck:tests` refuses anything only a browser has.

The driver is per run: `apps/kira-space/playwright.gpui.config.ts` sets `KIRA_UI_DRIVER=gpui`, which only the
fixtures read. `bun run test:ui:gpui [--blank] [playwright args]` builds the host and runs that config.

| Variable | Meaning |
|---|---|
| `KIRA_TESTHOST` | Path of the built host binary |
| `KIRA_UI_BLANK=1` | Driver starts the host with `--blank` |
| `KIRA_UI_TRACE=<dir>` | Matcher writes channel and arguments of each test there, on either driver |

## Host protocol

`kira-testhost [--blank]`. One process per Playwright worker, a fresh app context per test. One JSON object per line:
requests on stdin, replies on stdout, one reply per request, in order. Stderr is log text. End of stdin quits.

The host never sleeps and never polls. After each command it runs until parked, runs next-frame callbacks until
none is left (more than 120 frames is error `animating`), draws, then replies.

`--blank` draws an empty root for every view name, so only an assertion can fail a test.

### Reply

```
{ "id": 7,
  "result":    <per command>,
  "error":     { "kind": "not-built"|"panic"|"closed"|"bad-request"|"animating", "message": string },
  "calls":     [ { "id": 3, "method": "AdeTaskService.Board", "args": [ ... ] } ],
  "cancelled": [ 3 ],
  "streams":   [ { "stream": 1, "opened": "engine"|"gitgraph" },
                 { "stream": 1, "data": "<base64>" },
                 { "stream": 1, "closed": true } ],
  "tree":      <Node>,
  "errors":    [ { "kind": "panic"|"log", "message": string } ],
  "rawText":   [ string ] }
```

Every field but `id` is omitted when empty. `calls`, `cancelled`, `streams` and `errors` hold what happened since the
last reply; each entry is reported once. `tree` is present only when it differs from the last one sent. `method` is
the `kira-wire` method name; `args` is the argument array (the carrier takes element 0).

`rawText` lists strings the text system laid out that no mark recorded: text a spec could never see.

A panic is caught, reported and ends the context. A logged error is reported; the driver fails the test.

### Commands

Every request is `{ "id": n, "cmd": name, ... }`. Coordinates are logical pixels from the window's top left.

| `cmd` | Fields | `result` |
|---|---|---|
| `open` | `view`, `args?` (view's own argument list), `width`, `height`, `storage` (key to string), `now` (ms since epoch), `windowKey`, `pixels?`, `mac?` (the app reports macOS, as a web spec's WebKit does; not with `pixels`) | none. Replaces an open context. Unknown view: error `not-built`, message `not built: <view>` |
| `close` | | `{ "leaks": [string], "open": [call id], "storage": { key: string } }` |
| `storage` | | `{ key: string }`: what local storage holds now |
| `mouse` | `type` (`move`, `down`, `up`), `x`, `y`, `button?` (`left`, `right`, `middle`), `clicks?`, `modifiers?` (`shift`, `ctrl`, `alt`, `cmd`) | none |
| `wheel` | `x`, `y`, `dx`, `dy` (DOM sign: positive scrolls right and down), `modifiers?` | none |
| `hit` | `node` (tree `n`), `x`, `y` | `{ "hit": bool, "top": n or null }`: whether that mark's hitbox is hovered at the point, else what covers it |
| `focus` | `node` (tree `n`) | `{ "focused": bool }`: the mark takes the keyboard focus; `false` when it tracks no focus handle |
| `key` | `key`, a GPUI chord such as `ctrl-shift-z`; `secondary` stands for `cmd` on macOS, `ctrl` elsewhere | `{ "handled": bool }` |
| `text` | `text`, typed one keystroke per character into the focused input | none |
| `resize` | `width`, `height` | none |
| `answer` | `call`, then `result` or `error` (`{code, message, details?}`), `delayMs?` on the virtual clock | `{ "cancelled": true }` if the app dropped the call, else none |
| `emit` | `channel`, `payload`, `window?`, `focused?` (`Event` of `kira-backend`) | none |
| `stream` | `stream`, then `data` (base64) or `close: true` | none |
| `clock` | `advance` (ms), or `next: true` (jump to the next timer) | `advance`: none. `next`: `{ "advanced": ms }`, `null` with no pending timer |
| `cursor` | | `{ "cursor": string }`: the pointer asked for where the mouse is, by CSS name. The driver answers `style(x, 'cursor')` with it, after a hover |
| `holdwork` | | none: work started through `kira_core::background` from now on does not start (`holdWork` of `driver/web.ts`; no-op on web) |
| `clipboard` | `text?` | without `text`: `{ "text": string or null }`; with it: writes |
| `screenshot` | `path` | `{ "width", "height" }`; writes a PNG of the window, needs `pixels` at `open` |

The driver holds key modifiers itself (`keyboard.down`), and passes them on later mouse and key commands.

### Real window

`kira-testhost --window --backend <kira-backend>` (Linux, X11) runs `kira-app`'s own start on the real platform with
a real backend and the data directory of `KIRA_SPACE_HOME`. Specs: `apps/kira-space-gpui/specs/desktop.ts`. Input goes
through XTEST (`harness::xtest`). There is no virtual clock and no mock, so a command about either is `bad-request`, as
`open` and `close` are. A request takes `window: n`; a reply carries that window's tree and `windows`
(`n`, `key`, `title`, `active`, `minimized`, `bounds`).

| `cmd` | Fields | `result` |
|---|---|---|
| `read` | | none: the tree as it is now |
| `call` | `method`, `args` | `{ "ok": result }` or `{ "failed": message }` |
| `closewindow` | | none: asks the window to close, as the window manager does |
| `reopen` | | `{ "raised": bool }`: what a Dock click does on macOS |
| `stats` | | `{ "rssKb", "maxGapMs" }`; the longest the window went without a turn since the last one |

`mouse`, `key`, `text`, `resize` and `clipboard` work as above.

The host ends the process inside its own quit handler. `kira-app`'s way out after the loop (stores drop, `ExitCode`
from the shared code) therefore runs in no spec: exit codes 0 and 5 are proven for the host alone.

A `terminal-row` carries what its first visible cell is drawn with (`data-color`, `data-background`, `data-bold`,
`data-italic`, `data-underline`) and the columns of its wide cells (`data-wide`): the row's text is not painted, so its
runs hold no colour.

`real-*.spec.ts` run whole features this way: git on a real repository, Studio on real database servers, containers,
two windows. They also need `dbus-daemon` (a private session where `internal/flowtest/fakeportal` answers the folder
dialog) and docker (Go `testsupport` starts the database servers); without it those cases fail.

### Tree

```
Node = { "n": 12, "testid": "grid-cell", "attrs": { "data-column": "id" },
         "role"?: string, "label"?: string, "value"?: string,
         "selected"?: bool, "expanded"?: bool, "checked"?: "true"|"false"|"mixed",
         "disabled"?: bool, "focused"?: bool,
         "opacity"?: number,
         "box": Rect, "clip": Rect | null,
         "level"?: number,
         "background"?: colour, "border"?: colour,
         "radius"?: number | [number, number, number, number],
         "borders"?: { "top"|"right"|"bottom"|"left": { "width": number, "color": colour } },
         "scroll"?: { "left", "top", "width", "height" },
         "children": [ Node | Text ] }
Text = { "text": string, "box": Rect, "clip": Rect | null, "runs": [ { "start", "end", "color": colour } ],
         "font"?: { "size", "weight", "family" }, "ink"?: { "x", "w" }, "align"?: "center" | "right" }
Rect = { "x", "y", "w", "h" }
colour = "#rrggbb" | "#rrggbbaa"
```

The root is a `Node` without `testid`. `n` identifies a node within the current tree only. `box` is the laid out
box, `clip` its part inside the content mask (`null` when none). `scroll.width` and `height` are the content size. `ink` is
where a one-line text's glyphs start and how wide they run; its `box` is the laid out line.

## Marks

A view gives a mark a test id and plain `data-*` values, nothing else. Role, label, value, selected, expanded,
checked, text, colour and disabled come from the drawn element.

`opacity` is the product of the `kira_ui::faded` ancestors' alpha, present below 1. GPUI applies an element's
opacity at paint, so a recorded text colour would otherwise miss a parent's fade: the record scales each text run's
alpha by it. `faded` is the only way the app sets opacity (`scripts/check-tokens.sh` refuses `.opacity(`).

Typed `data-*` on `Mark` (`kira-ui/src/mark.rs`): `variant`, `tone`, `kind`, `pane`, `layout`, `diff`, `depth`,
`pending` (`edit`, `delete`), and the booleans `selected`, `masked`, `indicator`, `active`, `focused`, `solid`,
`stale`, `dragging`, `dashed`, `spinning`, `visible`, `fk`, each `"true"` or `"false"`. `heading(level)` sets role
`heading` and the level. An icon is `kira_ui::icon(name)`: test id `icon`, `data-icon`, `data-spinning`.

### Attributes without a mark field

The web attributes below have no drawn-element field. A mark carries each as the native field or `data-*` named here;
a spec reads that name.

| Web | Mark |
|---|---|
| `data-state` (filter checkbox: `on`, `off`, `partial`) | native `checked`: `true`, `false`, `mixed` |
| `aria-valuenow` | native `value` |
| `aria-current`, `aria-busy` | `data-current`, `data-busy` (`"true"`/`"false"`) |
| `aria-pressed` | native `checked` of a `button`; the driver names it `aria-pressed` |
| `aria-invalid` | `data-invalid="true"`; the driver names it `aria-invalid` |
| `placeholder` | native `placeholder`; the driver names it `placeholder` |
| `aria-describedby`, `aria-activedescendant` | `data-describedby`, `data-activedescendant`: the test id of the mark named |
| `aria-haspopup` | `data-haspopup`: `menu`, `dialog`, `listbox` |
| `aria-level` (not a heading) | `data-level`; a heading is role `heading` with its level |
| `aria-posinset`, `aria-setsize`, `aria-rowcount`, `aria-valuemin` | `data-posinset`, `data-setsize`, `data-rowcount`, `data-valuemin` |
| `aria-keyshortcuts` | `data-keyshortcuts` |
| `type`, `readonly`, `tabindex`, `src`, `alt`, `width` | `data-type`, `data-readonly`, `data-tabindex`, `data-src`, `data-alt`, `data-width` |

## Widget gallery and shared widget specs

Specs of `kira-ui` widgets live in `apps/kira-space/tests/ui/widgets/`, one file per group, and run on both drivers.

| Part | Where |
|---|---|
| GPUI pages (`controls`, `forms`, `overlay`, `lists`, `panels`) | `crates/kira-gallery`; window binary needs feature `gallery`, off in `kira-app` |
| Test host views | `gallery-<page>`, plus `gallery-log-live` (a log with an append button) |
| Coverage check | `crates/kira-gallery/src/coverage.rs`: every public widget export of a `kira-ui` family appears in a gallery page, or sits in `NOT_WIDGETS` with a reason |
| Web twin | `driver/gallery/`: one Vite build per page of the real Vue components, `bun run build:gallery`, output `node_modules/.cache/kira-gallery/<page>` |
| Shared data | `driver/gallery/gallery.json`, read by the twin |
| Fixture | `tests/ui/widgets/fixtures.ts`: `galleryTest(page, readySelector)` serves the build on web and opens `gallery-<page>` on GPUI |

`build:test` builds the twin. The twin ships in no build: it is not under any app's source root.

Web states the truth: a spec is written and run on web first, then on GPUI. A difference between the two is a widget
bug, never a looser assertion.

## Look compare

The `visual` specs name the states, with `look(target, name)` of their fixtures. Without `KIRA_LOOK` that is
`toHaveScreenshot` on web and nothing on GPUI. With `KIRA_LOOK=<dir>` each side writes `<dir>/web|gpui/<state>.json`
(the mark tree; web derives it from the DOM and `driver/parts.ts`), and `KIRA_LOOK_PICTURES=1` adds a full PNG at
scale 2. GPUI draws through `HeadlessAppContext` and a wgpu renderer, so pictures need a Vulkan driver (lavapipe
is enough). `specs/look/compare.ts` pairs the two, judges against `specs/look/accepted.ts` and, with `--pictures`,
puts each pair side by side. How to run it: `apps/kira-space-gpui/README.md`. It is a tool, not a gate.

A state only one side can draw is a finding (`(state) | present`). `picture: false` marks a state that exists for
the compare only.

## Run rules

- An action ends when no open call is left that the spec does not hold.
- An assertion checks once. On failure it jumps to the next timer and checks again, until the virtual time waited
  reaches Playwright's timeout or no timer is pending. Then it fails once, with the tree excerpt.
- A call no mock answers fails the test at teardown.
- `toBeVisible` needs a non-empty box with a non-empty `clip`: an element scrolled out of sight is not visible here,
  though Playwright accepts it. Actions scroll into view first, and an element still clipped is refused (`clipped`).
- A call id never repeats in one host process, across contexts (`kira-backend`'s fake draws from one counter).

## Locking specs

- A spec takes `test`, `expect`, `part`, `style`, `scroll`, `clipboard`, `settle` and the `Ui*` types from
  its `tests/ui/fixtures` import, not from the driver modules: one import line, or `lint:dup` counts the same block in
  every spec. Support files and scenarios import the driver modules.
- check-conventions N28 (`scripts/checks/specNeutral.ts`) refuses browser access, class, tag and XPath selectors
  and `'REASON?'` in a spec. It has no allow list.
- A test only a browser can run carries Playwright's `tag: '@web'`, never `@web` in its title. A spec takes web-only
  helpers (`testing/ui/webOnly.ts`) from its fixtures import. The raw hatches (`webEval`, `webEvalAll`,
  `cdpSession`, `webRoute`, `webInitScript`) sit in a helper or an `@web` test, never in an untagged test body.
- A test of what only the desktop app does carries `@desktop` in its title; the web `ui` project leaves it out.
- `scripts/checks/specLock.ts` locks each spec and the files that decide what a spec proves by git blob id. One
  lock file per stream, `baselines/spec-lock/<stream>.json`; `p961.json` also holds the first ids. The rows of all
  files must lead each path from its first id to its id in the tree, so two streams changing one spec from the same
  id fail. Without lock files nothing is locked; `--write` locks the first time, `--row <stream> "<reason>"` records
  a later change. Rows are append-only per file and their commit holds only locked files.
- `bun scripts/checks/gpuiPending.ts <report.json> [--update] [--full]` compares a Playwright JSON report with
  `baselines/gpui-pending.json`. A key is `<file under tests/ui> › <describe titles> › <title>`. The list only
  shrinks; `--full` also drops keys the run did not reach. On a merge or rebase conflict run `--resolve`: it
  keeps the keys both sides list. Never edit the conflict by hand.

## TypeScript driver

`driver/gpui.ts` (session, page, locator), `gpuiExpect.ts`, `selectors.ts`, `style.ts`, `realm.ts`, `host.ts`.
`fixtures.ts` is the one reader of `KIRA_UI_DRIVER`; on GPUI no browser and no static server start.

In-page mocks run unchanged in a Node `vm` realm per context, with virtual timers. A host call is a `fetch` of
`/wails/runtime` in that realm, so a mock that wraps `fetch` sees it first. Host streams reach the realm's
`window._wails.streamFactory`.

### Differences from web

| Spec writes | On GPUI |
|---|---|
| `toHaveClass`, `toContainClass`, `toHaveJSProperty`, `toHaveScreenshot` | Throws, negated too: a mark has no class or DOM property. Assert a state attribute, `toHaveCSS`, or tag `@web` |
| `toHaveCSS`, `style` | `color`, `background-color`, `border-color`, `border-radius`, `opacity`, `width`, `height`, and a border side's width and colour. Another property throws |
| Selector | `data-*`, `role`, `value`, `disabled`, `aria-label`, `aria-selected`, `aria-expanded`, `aria-checked`, `aria-disabled`. A class, id, tag, `data-state`, other attribute or XPath throws; so does `getAttribute` of one |
| `focus`, `press` on a locator | Clicks first when it is not focused |
| `blur`, `selectOption` | Throws |
| `clock.setFixedTime`, `clock.setSystemTime` | Throws |
| `timezoneId`, `locale` options | The window's clock takes them; UTC and `en-US` when absent |
| `goto`, `reload` | Fresh view and mocks, same backend answers |
| A mock that computes its answers | `serveService(page, prefix, answer)` in `mockRuntime.ts`, on both drivers; never `page.route` |

A missing element passes `toBeHidden`, `not.toBeVisible`, `not.toBeAttached` and `toHaveCount(0)`. It fails every
other assertion in both directions, as in Playwright. `expect.poll` and `toPass` retry on virtual time.

### Teardown

A call with no mock, an app error, text no mark records and a host leak each fail the test. A spec that means one
drains it first: `report(page)` from `driver/web.ts`. Spec fixtures do not export it: only a driver case
reads it.

### Comparing drivers

`bun scripts/checks/traceCompare.ts <web trace dir> <gpui trace dir>` reads the two `KIRA_UI_TRACE` directories and
fails on a test whose channels or arguments differ. A blank run (`--blank`) ends with
`scripts/checks/blankReport.ts`, which lists the tests that passed against an empty screen.

### Pending tests

`scripts/checks/baselines/gpui-pending.json`, ratchet format: one metric per test, key
`<file under tests/ui> › <describe titles> › <title>`. The config leaves them out;
`KIRA_UI_PENDING=include` runs them, and so does a blank run.

The first list (2,347 tests) came from one full GPUI run of the web specs (2,392 reached, 45 pass). A ratchet
row has no reason field, so the reasons live here, by failure line of that run:

| Count | Reason |
|---|---|
| 2,182 | `not built: app`: the spec opens the app view, which does not exist on GPUI yet. Includes `grid-copy-insert:60`, `grid-copy-menu:66` and `:181`, `grid-copy-truncated:52` (each opens `app` and fails at once) |
| 99, 32, 22, 3 | `not built:` `ade-review-window`, `ade-files-window`, `opened-files-window`, `config-sync-window` |
| 9 | `timezoneId and locale have no meaning on GPUI`: `cell-editor` and eight `proof-markdown` tests set them per test; they wait for the P960 clock and locale |

A test leaves the list when it passes; `--full` after a run drops it. Driver time per test, 42 contract cases, one
worker, fresh context each: median 87 ms, p90 133 ms, min 52 ms (P957: 87 to 128 ms).

### Blank run

`test:ui:gpui -- --blank` over every test (2,392): 19 pass, 534 fail outside `expect`, 1,839 fail in `expect`. The 19
passes, each with its reason:

- 16 are absence claims (`toHaveCount(0)`, `toBeHidden`, "opens nothing") that an empty screen satisfies:
  `ade-agent-port` restore cancelled; `ade-v2-git-exec` push raises no card; `ade-v2-kira-requests` no wait;
  `ade-v2-review` other window boots the workbench and no uncommitted section; `ade-v2-status-glance`; `ade-v2-task-step`
  no editor; `agent-usage` hidden; `host-offline` picker hidden; `module-actions` three "does nothing"; `repo-config-file`
  no notice; `datagrip-import` cancel; `dbmcp-approval-mode` no mismatch tag; `mcp-prepare` other window. The same spec
  or its neighbours hold a present claim on the same mark.
- 3 are backend contract tests with no screen (`connection-explain-threshold`, `connection-mcp-expensive`,
  `e2e-select-failures-db`); they pass on the real host too.

### Driver contract

`driver/contract/cases.ts` holds the cases; `apps/kira-space/tests/ui/driver-contract.spec.ts` runs them. Web loads
`driver/contract/probe/index.html`; GPUI opens the view `probe`, which must draw that page's test ids, at its
positions and sizes (window 1440 x 960, absolute boxes), with the same behaviour:

- Every backend call is `AppService.Info` with one argument object: `{}` (`call`), `{ held: true }` (`call-held`),
  `{ n: 1 }` and `{ n: 2 }` (`call-two`). The screen shows the result's `version`, or `error: <message>`.
- `probe:event` with `{ text }` sets `event`.
- `arm` enables `later` after 1000 ms. `open-popup` covers `under` for 500 ms. `debounce` copies its value to
  `debounced` 300 ms after the last change. `never` shows `armed`, then `tick <n>` every 100 ms without end.
- `copy` writes `copied` to the clipboard. `panic` panics. `log-error` logs `probe logged error`. `raw` draws
  `unmarked words` outside any mark.
- `scroller`: 200 x 100, fifty `row` marks of 20 px (`data-row`), a click sets `picked`. `clipped` lies outside
  `clipper`'s content mask. `cover` lies over `covered`.
- `leak` keeps an entity past the window, so `close` reports it.
- `toggle` flips its `expanded` and `tab`'s `selected`. `lying`: draws `Red`, colour `#cc0000` on `#dddddd`, with
  `data-label="Green"`.

## Host internals

`crates/kira-testhost`, layer `test`. One app context is a `TestAppContext` with the platform's own text system,
the bundled Inter and JetBrains Mono, reduced motion and GPUI leak detection. With `pixels` it is a
`HeadlessAppContext` with a renderer and the app's assets.

Views: `app` (`kira-app`'s window over the fake backend, what most specs open), `grid` (arguments of `examples/grid`)
and `probe` (no arguments), one case per driver contract item, in `src/views/probe.rs`. `ade-review-window`,
`ade-files-window`, `opened-files-window` and `config-sync-window` open the app too: the backend's answers give the
window its role. A new view is one arm in `src/views/mod.rs`. `open` installs a fixed `kira_core::clock::Clock` at `now` in `timezone` and `locale` (UTC and `en-US` when absent),
and a `MemoryStorage` of `storage` as `kira_core::persisted::Persisted`. Each storage value is parsed as JSON, or kept
as a string when it is not JSON. `close` returns what the app wrote, a string as itself and anything else as JSON text,
and the next `open` starts from it. For `app`, `close` drops the app's globals before the leak check.
`windowKey` is `Env::window_key`; the `probe` root shows it as `data-window-key`.

Choices the wire leaves open:

- `runs` offsets count UTF-16 units, as a JavaScript string does.
- `key` and `text` send key down, then key up: GPUI clicks a focused element when `enter` or `space` is released.
- `background` and `border` come from quads painted on a mark's exact box. Two elements on one box are not told
  apart.
- `borders` lists the sides with a border, each with its width in logical px and colour; `border` is the colour of
  the topmost border on the box. `level` is the node's accessibility level (heading, tree depth).
- `top` of `hit` is the last node in paint order hovered at the point.

`legacy.rs` only reshapes the node list that `harness/src/hook.rs` answers (`nodes`); it holds no copy of the hook's
store or commands. JSON number and colour formatting is `hook::round2` and `hook::hex`, shared with `tree.rs`.

`grid` marks through `harness/src/hook.rs`, not `kira_ui::mark`. The host rebuilds its node list into the web
grid's shape (`data-grid`, `grid-header-cell`, `grid-viewport`, `grid-row`, `grid-gutter-cell`, `grid-cell`); the
active cell carries `data-active`. For this view `rawText` is not reported, and `hit` is geometry, not a hitbox.
In `gpui-component` 1.1.0 (latest release) a drawn `TableState` stored its context menu trigger in `row_menu`, and
that trigger holds the menu builder, which captured the table's own `Entity`: the table never dropped and `close`
reported `TableState` and `SelectionEvents`. `apps/kira-space-gpui/vendor/gpui-component` is a copy of 1.1.0 wired in
by `[patch.crates-io]`, with one hunk (`table/state.rs`: the builder holds a `WeakEntity`; see its `KIRA-PATCH.md`).
Drop the copy and the patch entry when a release fixes it.

`apps/kira-space-gpui/specs/parity.spec.ts` runs one grid scenario on a real window and on this host.

CI's `gpui-window` job runs every spec in `specs/`.
`terminal` runs a pinned `claude` offline, up to its start screen only.

On Linux the window specs run under Xvfb on lavapipe (default). On macOS run them with
`KIRA_POC_HOST=direct bun test apps/kira-space-gpui/specs/<spec>`: the example opens a real window on the session
display, and the harness prints `gpu: unknown driver=` there, which the driver accepts. `press` maps `secondary` to
cmd on macOS and ctrl elsewhere, as the test host does.
