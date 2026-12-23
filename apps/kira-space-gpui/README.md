# Kira Space, GPUI app

Cargo workspace of the GPUI desktop UI that replaces the web renderer. It started as a proof of concept: `harness/`
and `examples/` are that PoC and leave the tree as their crates land under `crates/`. Nothing in the shipped app
builds or imports it yet.

## Linux setup

```sh
apt-get install -y mesa-vulkan-drivers vulkan-tools xvfb xauth imagemagick fonts-inter \
  fonts-jetbrains-mono libfontconfig-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev pkg-config clang
```

`rustup` installs the pinned toolchain (`rust-toolchain.toml`, 1.100.1, about 600 MB) on the first `cargo` call
inside `apps/kira-space-gpui/`. The machine default stays as is. Rust 1.97 fails: `gpui-macros` 0.3.0 needs
`trim_prefix_suffix`.

Only `libxkbcommon-x11-dev` was proven missing (link error `-lxkbcommon-x11`) on the cloud container image. The
other packages were already present there; no bare image was tested. If the linker names another library, add
its `-dev` package. Vulkan, EGL and fontconfig load at run time, so a missing driver shows up as the GL fallback
below, not as a build error.

## Run headless

```sh
apps/kira-space-gpui/scripts/run-headless.sh <example> [shot name] [-- example args]
```

Builds the example, runs it under `xvfb-run` on lavapipe (software Vulkan), waits for the first paint and writes
`shots/<shot name>.png`, default name is the example. Output is 2048x1280: window 1024x640 at scale 2, the same
`WINDOW` and `SCALE` as `packages/workbench/src/testing/screenshots/capture.ts`. Output is deterministic.

| Env | Default | Meaning |
|---|---|---|
| `SCALE` | `2` | `GPUI_X11_SCALE_FACTOR` |
| `SETTLE` | `0.5` | seconds to wait after first paint |
| `KIRA_CARGO_TARGET` | `~/.cache/kira-cargo-target` | shared target dir, see "Disk" |
| `VK_ICD_FILENAMES` | `/usr/share/vulkan/icd.d/lvp_icd.json` | Vulkan driver |
| `WM` | unset | window manager to start first, e.g. `openbox`; needed to show selections and carets |
| `KIRA_POC_WINDOW` | `1024x640` | window size in CSS px, `WxH` |
| `KIRA_POC_NO_HOVER` | unset | removes the table hover row; under Xvfb the pointer sits at the window centre and paints one |

The script exits 1, printing the example's log, if the example exits or never paints, or if the driver is not
`llvmpipe`.

- Without a Vulkan driver GPUI falls back to GL on llvmpipe silently, with the same pixels. Only the `gpu:` line
  differs (`driver=llvmpipe` against an empty driver), so the script checks it.
- Never capture with `import -window <title>`: it hangs forever if the window does not exist yet.
- `libEGL warning: DRI3 error` on every run is harmless.
- Software rendering proves look and behaviour only. Frame times, RAM and CPU need real hardware.

## Drive an example

`scripts/run-headless.sh --serve <example> [-- args]` builds, starts Xvfb by hand (`xvfb-run` backgrounds its
command and takes stdin away) and runs the example with `KIRA_POC_HOOK=1`, stdin and stdout attached. The hook
(`harness/src/hook.rs`) reads one JSON object per stdin line and answers one per stdout line; end of stdin quits.
Without the variable nothing starts and the examples paint as before.

| Request | Answer |
|---|---|
| `{"id":1,"cmd":"find","node":"grid-cell:0:id"}` | `result`: `{id,x,y,w,h,text,color,background,fontSize,selected}` in CSS px, or `null` |
| `{"cmd":"nodes","prefix":"grid-"}` | the marked nodes whose id starts with the prefix |
| `{"cmd":"mouse","type":"move\|down\|up","x":1,"y":2,"modifiers":["shift"],"clicks":2}` | real mouse events through `Window::dispatch_event` |
| `{"cmd":"wheel","x":1,"y":2,"dx":0,"dy":28}` | a scroll event; positive is right and down, as in the DOM |
| `{"cmd":"resize","width":600,"height":300}` | resize the window, answer once it has the size |
| `{"cmd":"key","key":"ctrl-c"}`, `{"cmd":"text","text":"abc"}` | `Window::dispatch_keystroke`, so the keymap and text input run; `true` if handled |
| `{"cmd":"clipboard"}`, `{"cmd":"set_clipboard","text":""}` | the app's clipboard |
| `{"cmd":"frame"}`, `{"cmd":"quit"}` | wait for a full draw, exit |

`mouse` takes `"button":"right"`. Any request takes `"window":n`: 0 (default) is the first window, others follow
in the order they are first seen open. A node also carries `attrs`, extra strings one example sets.

`specs/driver.ts` picks the host from `KIRA_POC_HOST`: `window` (default, the script above) or `direct` (the
example's binary on the current display). The in-process test host has its own protocol:
`docs/architecture/gpui-testing.md`.

Errors come back as `{"id":1,"error":"..."}`. Nodes are marked in the examples with `hook::mark` (an absolute
full-size `canvas` that records its box when the frame prepaints, no hitbox). Grid ids: `grid-cell:<row>:<column>`,
`grid-gutter:<row>`, `grid-header:<column>`, `cell-editor`, `grid-status`, each text also as `<id>/text` and the
header badge as `<id>/badge`; editor: `editor`. `specs/driver.ts` wraps this for `bun test`.

```sh
bun test apps/kira-space-gpui/specs                 # specs/grid-copy.spec.ts, headless, about 6 s
```

What it does not cover: the hook enters below the X server, so X event decoding, pointer grabs, IME and window
focus are not exercised. Enter reaches the input as a `"\n"` text after the action (the library propagates it
when `submit_on_enter` is set); the grid strips that newline before it commits. `accesskit` was looked at first:
its tree can be read with a bus, but it cannot click, press keys or read a clipboard, so it cannot drive this scenario.

The scenario is the keyboard half of `apps/kira-space/tests/ui/studio/grid-copy-menu.spec.ts:180`. Side by side:

```ts
// Playwright (web app)                                    // bun test (GPUI)
await gutterCell(page, 0).click();                          await gutter(0).click();
await gutterCell(page, 1).click({ modifiers: ['Shift'] }); await gutter(1).click({ modifiers: ['shift'] });
const kbRows = await keyboardCopy();                        const kbRows = await keyboardCopy();
expect(kbRows.split('\n')).toHaveLength(2);                 expect(kbRows.split('\n')).toHaveLength(2);
await gridCell(page, 0, 'id').click();                      await cell(0, 'id').click();
await gridCell(page, 2, 'id').click({ modifiers: ['Shift'] }); await cell(2, 'id').click({ modifiers: ['shift'] });
expect(await keyboardCopy()).toBe('1\n2\n3');               expect(await keyboardCopy()).toBe('1\n2\n3');
await gridCell(page, 1, 'id').click();                      await cell(1, 'id').click();
expect(await keyboardCopy()).toBe('2');                     expect(await keyboardCopy()).toBe('2');
```

The `menuCopy` lines are not translated: the example has no context menu. A second test double-clicks a cell, types
`abc`, presses Enter and copies it back.

## Compare with the web app

```sh
bunx playwright test --config=apps/kira-space/playwright.config.ts --project=screenshots gpui-reference   # web side
bun apps/kira-space-gpui/specs/compare.ts                                                                              # GPUI side, join
```

The first writes `shots/compare/web-*.png`, `web-metrics-*.json` and the data the grid shows
(`examples/grid/testdata/{spike-grid,big-rows}.json`), from the app's own capture seam (same window 1024x640, scale
2, JetBrains Mono). The second measures GPUI through the hook (grid) and from pixels (console, one function on both
images), writes `shots/compare/{compare.md,gpui-metrics.json,side-*.png}` (web left, GPUI right) and exits 1 on a
difference that is not in its `ACCEPTED` list with a reason. Measured, 613 values: 601 equal within 1 px (colours and
font sizes exactly), 12 accepted.

| Property | Web | GPUI |
|---|---|---|
| Header height, row stride | 28, 28 | 28, 28 |
| Header text x (`id`, `active`, `created_at`, `col1`) | 64, 160, 256, 420 | 64, 160, 256, 420 |
| Cell text x (`active`, `created_at`, `col1`), `id` right edge | 161, 257, 421, 143 | 161, 257, 421, 143 |
| Font sizes: header, cell, gutter, PK | 11, 12, 10, 10 | 11, 12, 10, 10 |
| Colours: header text, gutter text, PK | `#d4d4d8`, `#8e8e97`, `#d5b449` | same |
| Colours: number, boolean, temporal | `#b4c79e`, `#6e9fd8`, `#c296c4` | same |
| Backgrounds: header and gutter, selected cell | `#212125`, `#36363c` | same |
| Cell editor box (x, y, w, h) | 412, 34, 106, 18 | 412, 33.5, 106, 18 |
| Console: line number right edge, text left, background | 35.5, 47.5, `#1b1b1e` | same |
| Console: line number colour, comment, keyword | `#a1a1aa`, `#7f9a6f`, `#6e9fd8` | same |

Remaining differences, each seen in `shots/compare/side-*.png`:

- Sort arrows in every web header: the GPUI grid has no sort. The web keeps room for them right of the `PK` badge, so
  the badge sits 17 px further left there (accepted, x 115 against 132).
- Web draws a horizontal scrollbar strip and a vertical scrollbar gutter inside the region, so it shows 14 rows and
  stops the last column earlier. The GPUI grid shows a 15th partial row and no scrollbar in these shots.
- Cell editor: the web shows a caret and a selection; GPUI paints neither without a window manager (as in
  `shots/grid-editor.png` under no WM). The web keeps the edited cell's element under the editor (accepted).
- Console: Monaco `vs-dark` defaults the app theme does not override (function names `#ff00ff`, brackets `#ffd700`,
  operators and `join`/`in` `#778899`, active line number `#c6c6c6`) show in the web only; GPUI keeps the app's
  syntax tokens (accepted). The web shows an overview ruler at the right edge; GPUI has none.
- Text antialiasing differs (GPUI per-channel coverage, WebKit grey), so a pixel count is no parity measure: at a 10%
  fuzz 54,863 of 1,313,120 pixels differ in the grid, 54,774 in the selection state, 29,292 of 769,872 with the
  editor open, 33,599 of 1,414,416 in the console.

Not refreshed: `shots/grid-sidecar*.png` (need the Go sidecar) predate the restyle. The `editor-undo` and
`editor-cursors` shots caught the caret in its blink-off phase.

## Real window

```sh
scripts/cargo.sh run --release -p hello     # from the repo root
```

On macOS only `hello`, `grid` and `editor` were built and started, on a CI runner. The Metal shader compiler comes with Xcode; the `gpui_platform` feature `runtime_shaders`
exists for machines without it.

## Add an example

1. Create `examples/<name>/Cargo.toml` with `harness`, `gpui` and `gpui-component` as `workspace = true`
   dependencies. Package name equals directory name.
2. In `src/main.rs`, call `harness::run("<name>", |window, cx| cx.new(|cx| MyView::new(window, cx)))`.
   Read any app token through the `Tokens` global: `cx.global::<Tokens>().color("bg")`.
3. Run `scripts/run-headless.sh <name>`.

`members = ["harness", "examples/*"]` picks it up; no workspace edit. Every new crate adds entries to
`Cargo.lock`; never `cargo update`, always build with `--locked` after the first resolve.

Tokens come from `packages/theme/src/tokens.css`, included at compile time and read by name. Never copy a
colour, size or radius into Rust.

## Pins and licences

| Crate | Pin | Licence |
|---|---|---|
| `gpui` | `=0.3.0`, features `font-kit`, `x11` | Apache-2.0 |
| `gpui_platform` | `=0.3.0`, features `font-kit`, `x11` | Apache-2.0 |
| `gpui-component` | `=1.1.0` | Apache-2.0 |
| `gpui-kit-assets` | `=1.1.0` | Apache-2.0 |
| `serde_json` | `1.0.157` (harness, hook) | MIT OR Apache-2.0 |
| `async-channel` | `2.5.0` (harness, hook) | Apache-2.0 OR MIT |
| Rust | `1.100.1` | MIT OR Apache-2.0 |

`gpui-component` 1.0.0 and 1.1.0 are the newest versions that depend on `gpui` 0.3.0; later ones need the fork
`gpui-pre`. Fonts (Inter, JetBrains Mono) come from the Debian packages, OFL-1.1; none is committed, and the app
itself ships neither. Without them the harness prints a line and uses the system font.

`lint:licenses` reads Go and JS only. Whole-graph check, all targets (752 crates, all from crates.io; 753 in `Cargo.lock`, the `bench` feature adds `hdrhistogram`):

```sh
cargo metadata --locked --format-version 1 |
  jq -r '.packages[] | select(.source) | .license // "NONE"' | sort | uniq -c | sort -rn
```

Everything is MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, 0BSD, CC0, Unlicense or offers one of them as an
`OR` choice, except: `option-ext` 0.2.0 (MPL-2.0, Linux and macOS, via `dirs`), `cbindgen` 0.28.0 (MPL-2.0,
macOS build tool), `dwrote` 0.11.5 (MPL-2.0, Windows only), `xxhash-rust` 0.8.21 (BSL-1.0, Boost, not BUSL). MPL-2.0
is `review` in `scripts/checks/licensePolicy.json`.

## Build cost

Cold `cargo build --locked -p hello`, 2026-12-22, 4 cores, dependencies at `opt-level = 1`, `debug = false`,
`incremental = false`: 10 min 18 s, target dir 1.9 GB. A rebuild of the harness and one example takes 2 to 3 s.
`cargo clippy` adds about 440 MB. Dependency `opt-level = 0` builds in about 3 min but takes 2.3 GB and leaves
a large grid or a 5 MB file too slow.

## Disk

Every cargo call goes through `scripts/cargo.sh` (repo root): one target dir for all worktrees, default
`~/.cache/kira-cargo-target`. It is about 6 GB with dev, clippy and test artefacts of the PoC. A further worktree
adds 3 MB for `check` and `lint`, and 75 MB per linked binary. Check `df -h` before a cold build. Below 2 GB free:
delete the target dir. A `--release` build of `grid` needs its own dependency tree: measured 8 min 29 s cold,
2.0 GB.
