# GPUI experiment

Standalone cargo workspace. Tests whether [GPUI](https://www.gpui.rs) with `gpui-component` can carry Kira's
UI, mainly a SQL grid and a text editor. Not part of the app: nothing in the app builds or imports it, and it is
not merged.

## Linux setup

```sh
apt-get install -y mesa-vulkan-drivers vulkan-tools xvfb xauth imagemagick fonts-inter \
  fonts-jetbrains-mono libfontconfig-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev pkg-config clang
```

`rustup` installs the pinned toolchain (`rust-toolchain.toml`, 1.100.1, about 600 MB) on the first `cargo` call
inside `poc/gpui/`. The machine default stays as is. Rust 1.97 fails: `gpui-macros` 0.3.0 needs
`trim_prefix_suffix`.

Only `libxkbcommon-x11-dev` was proven missing (link error `-lxkbcommon-x11`) on the cloud container image. The
other packages were already present there; no bare image was tested. If the linker names another library, add
its `-dev` package. Vulkan, EGL and fontconfig load at run time, so a missing driver shows up as the GL fallback
below, not as a build error.

## Run headless

```sh
poc/gpui/scripts/run-headless.sh <example> [shot name] [-- example args]
```

Builds the example, runs it under `xvfb-run` on lavapipe (software Vulkan), waits for the first paint and writes
`shots/<shot name>.png`, default name is the example. Output is 2048x1280: window 1024x640 at scale 2, the same
`WINDOW` and `SCALE` as `packages/workbench/src/testing/screenshots/capture.ts`. Output is deterministic.

| Env | Default | Meaning |
|---|---|---|
| `SCALE` | `2` | `GPUI_X11_SCALE_FACTOR` |
| `SETTLE` | `0.5` | seconds to wait after first paint |
| `CARGO_TARGET_DIR` | `/tmp/gpui-target` | shared build dir |
| `VK_ICD_FILENAMES` | `/usr/share/vulkan/icd.d/lvp_icd.json` | Vulkan driver |
| `WM` | unset | window manager to start first, e.g. `openbox`; needed to show selections and carets |

The script exits 1, printing the example's log, if the example exits or never paints, or if the driver is not
`llvmpipe`.

- Without a Vulkan driver GPUI falls back to GL on llvmpipe silently, with the same pixels. Only the `gpu:` line
  differs (`driver=llvmpipe` against an empty driver), so the script checks it.
- Never capture with `import -window <title>`: it hangs forever if the window does not exist yet.
- `libEGL warning: DRI3 error` on every run is harmless.
- Software rendering proves look and behaviour only. Frame times, RAM and CPU need real hardware.

## Real window

```sh
cd poc/gpui && cargo run --release -p hello
```

macOS is not verified. The Metal shader compiler comes with Xcode; the `gpui_platform` feature `runtime_shaders`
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
| Rust | `1.100.1` | MIT OR Apache-2.0 |

`gpui-component` 1.0.0 and 1.1.0 are the newest versions that depend on `gpui` 0.3.0; later ones need the fork
`gpui-pre`. Fonts (Inter, JetBrains Mono) come from the Debian packages, OFL-1.1; none is committed, and the app
itself ships neither. Without them the harness prints a line and uses the system font.

`lint:licenses` reads Go and JS only. Whole-graph check, all targets (744 crates, all from crates.io):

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

One shared target dir, `/tmp/gpui-target`; parallel builds wait on its lock. Budget 3.5 GB: check
`du -sh /tmp/gpui-target` and `df -h /tmp` before a cold build. Below 2 GB free: `rm -rf /tmp/gpui-target`.
Do not build `--release` in a small container; it adds a second dependency tree.
