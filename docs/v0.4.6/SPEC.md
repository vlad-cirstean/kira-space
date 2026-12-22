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
| P953: SQL grid | Example `grid`: virtualised grid of 100k and 1M rows, fixed header, resizable columns, cell selection and copy, editable cell with multi-line paste, null display. Rows come from a synthetic source and from a small Go sidecar endpoint serving one query's pages as JSON (backend stays Go; reuse the existing page builders, no second implementation). Screenshots at 3 scroll positions. Notes every gap against `SlickGrid` behaviour in `apps/kira-space/frontend/src/studio/views/grid/slick/`. | Open |
| P954: Text editor | Example `editor`: open a SQL file (and a 5 MB file) with tree-sitter highlighting, selection, multi-cursor if the library gives it, undo, find, clipboard, side-by-side diff view with one inline widget standing in for blame. Notes every gap against the Monaco use in `packages/workbench/src/editor/` and `useDiffEditor`. Screenshots. | Open |
| P955: Look and one test | Style both examples like the current app (tokens, spacing, Inter) and compare screenshots with the same screens from the current web app (Playwright). Drive one scenario through a small automation hook (or `accesskit` if usable) and write the translated spec beside the Playwright one. | Open |
| P956: Findings | `docs/v0.4.6/plans/gpui-findings.md`: what worked, feature gaps per area, lines reused against written, licences per crate, software-render screenshots, what needs real hardware and the exact commands for the owner to run, a go or no-go recommendation with the cost of the rest of the rewrite. Chapter stays open after this phase. | Open |

## Results

### P952: GPUI harness (Done)

`poc/gpui/` cargo workspace (`members = ["harness", "examples/*"]`), pins `gpui` and `gpui_platform` `=0.3.0`, `gpui-component` and `gpui-kit-assets` `=1.1.0` (all Apache-2.0), toolchain 1.100.1 in `rust-toolchain.toml` (1.97 cannot build `gpui-macros` 0.3.0), `Cargo.lock` committed (744 crates). Harness reads colours, sizes and radii by name from `packages/theme/src/tokens.css`. `scripts/run-headless.sh <example>` runs under `xvfb-run` on llvmpipe, fails unless the driver is llvmpipe, writes a PNG under `shots/`; the `hello` example renders at 2048x1280 (verified by opening it). `cargo fmt --check` and `clippy -D warnings` clean. Cold build 10 min 18 s with dependencies at `opt-level = 1`, target 1.9 GB, rebuild 2 to 4 s. README and a `docs/DEV_ENVIRONMENT.md` section carry the setup. No repo check changed; no baseline raised.
