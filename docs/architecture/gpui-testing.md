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

While specs are converted, `api` resolves to `surfaceTransitional.ts` (Playwright's own types).
`apps/kira-space/tsconfig.neutral.json` maps it to the strict `surface.ts` and prints the residue.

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
| `open` | `view`, `args?` (view's own argument list), `width`, `height`, `storage` (key to string), `now` (ms since epoch), `windowKey` | none. Replaces an open context. Unknown view: error `not-built`, message `not built: <view>` |
| `close` | | `{ "leaks": [string], "open": [call id] }` |
| `mouse` | `type` (`move`, `down`, `up`), `x`, `y`, `button?` (`left`, `right`, `middle`), `clicks?`, `modifiers?` (`shift`, `ctrl`, `alt`, `cmd`) | none |
| `wheel` | `x`, `y`, `dx`, `dy` (DOM sign: positive scrolls right and down), `modifiers?` | none |
| `hit` | `node` (tree `n`), `x`, `y` | `{ "hit": bool, "top": n or null }`: whether that mark's hitbox is hovered at the point, else what covers it |
| `key` | `key`, a GPUI chord such as `ctrl-shift-z` | `{ "handled": bool }` |
| `text` | `text`, typed one keystroke per character into the focused input | none |
| `resize` | `width`, `height` | none |
| `answer` | `call`, then `result` or `error` (`{code, message, details?}`), `delayMs?` on the virtual clock | `{ "cancelled": true }` if the app dropped the call, else none |
| `emit` | `channel`, `payload`, `window?`, `focused?` (`Event` of `kira-backend`) | none |
| `stream` | `stream`, then `data` (base64) or `close: true` | none |
| `clock` | `advance` (ms), or `next: true` (jump to the next timer) | `advance`: none. `next`: `{ "advanced": ms }`, `null` with no pending timer |
| `clipboard` | `text?` | without `text`: `{ "text": string or null }`; with it: writes |

The driver holds key modifiers itself (`keyboard.down`), and passes them on later mouse and key commands.

### Tree

```
Node = { "n": 12, "testid": "grid-cell", "attrs": { "data-column": "id" },
         "role"?: string, "label"?: string, "value"?: string,
         "selected"?: bool, "expanded"?: bool, "checked"?: "true"|"false"|"mixed",
         "disabled"?: bool, "focused"?: bool,
         "box": Rect, "clip": Rect | null,
         "background"?: colour, "border"?: colour,
         "scroll"?: { "left", "top", "width", "height" },
         "children": [ Node | Text ] }
Text = { "text": string, "box": Rect, "clip": Rect | null, "runs": [ { "start", "end", "color": colour } ] }
Rect = { "x", "y", "w", "h" }
colour = "#rrggbb" | "#rrggbbaa"
```

The root is a `Node` without `testid`. `n` identifies a node within the current tree only. `box` is the laid out
box, `clip` its part inside the content mask (`null` when none). `scroll.width` and `height` are the content size.

## Marks

A view gives a mark a test id and plain `data-*` values, nothing else. Role, label, value, selected, expanded,
checked, text, colour and disabled come from the drawn element.

## Run rules

- An action ends when no open call is left that the spec does not hold.
- An assertion checks once. On failure it jumps to the next timer and checks again, until the virtual time waited
  reaches Playwright's timeout or no timer is pending. Then it fails once, with the tree excerpt.
- A call no mock answers fails the test at teardown.
- `toBeVisible` needs a non-empty box with a non-empty `clip`: an element scrolled out of sight is not visible here,
  though Playwright accepts it. Actions scroll into view first.

## Converting and locking specs

- `bun scripts/spec-conversion/codemod.ts [--dry] (--all | <file>...)` rewrites types, waits, part selectors,
  focus polls and browser reads. It changes how a value is read, never what is claimed. It prints `residue` (hand
  work) and `web-only` (tests that need a fate) lines. Every `'REASON?'` it writes needs a real reason.
- `bun scripts/spec-conversion/compare.ts <base> [file...]` fails on a claim that is lost or changed against
  `<base>`. A `note` line is for a reader to check. Run it on every converted file.
- `bun scripts/spec-conversion/phoneGraph.ts <file>...` fails for a file the phone build bundles. A new test id or
  a moved constant stays out of those.
- check-conventions N28 (`scripts/checks/specNeutral.ts`) refuses browser access, class, tag and XPath selectors
  and `'REASON?'` in a spec. An unconverted file has a lower-only hit count in `baselines/n28.json`.
- `scripts/checks/specLock.ts` holds the blob id of each spec and of the files that decide what a spec proves
  (`baselines/spec-lock.json`). Without that file nothing is locked; `--write` locks the first time, `--row
  "<reason>"` records a later change. Rows are append-only and their commit holds only locked files.
- `bun scripts/checks/gpuiPending.ts <report.json> [--update] [--full]` compares a Playwright JSON report with
  `baselines/gpui-pending.json`. A key is `<file under tests/ui> › <describe titles> › <title>`. The list only
  shrinks; `--full` also drops keys the run did not reach.
