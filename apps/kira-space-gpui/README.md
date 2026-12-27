# Kira Space, GPUI app

Cargo workspace of the GPUI desktop app: its crates are under `crates/`
([`gpui-ui.md`](../../docs/architecture/gpui-ui.md)). `harness/` holds what the test host shares. Build, run and
test commands: `docs/DEV_ENVIRONMENT.md` "GPUI app".

## Linux setup

```sh
apt-get install -y mesa-vulkan-drivers vulkan-tools xvfb xauth imagemagick fonts-inter \
  fonts-jetbrains-mono libfontconfig-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev pkg-config clang
# Real-window specs (docs/DEV_ENVIRONMENT.md "GPUI real-window specs")
apt-get install -y openbox vim less tmux
```

`rustup` installs the pinned toolchain (`rust-toolchain.toml`, 1.100.1, about 600 MB) on the first `cargo` call
inside `apps/kira-space-gpui/`. The machine default stays as is. Rust 1.97 fails: `gpui-macros` 0.3.0 needs
`trim_prefix_suffix`.

Only `libxkbcommon-x11-dev` was proven missing (link error `-lxkbcommon-x11`) on the cloud container image. The
other packages were already present there; no bare image was tested. If the linker names another library, add
its `-dev` package. Vulkan, EGL and fontconfig load at run time, so a missing driver shows up as the GL fallback
below, not as a build error.

## Look

The `visual` specs name the states (`look(...)`), `specs/look/states.ts` lists them. A look run writes
each state's mark tree, and `specs/look/compare.ts` holds it against a text dump per state in
`apps/kira-space/tests/visual/__gpui__/`:

```sh
KIRA_LOOK=baseline sh scripts/test-ui-gpui.sh --project=look   # fails on a difference or no dump
KIRA_LOOK=update sh scripts/test-ui-gpui.sh --project=look     # rewrites the dumps it draws
bun apps/kira-space-gpui/specs/look/compare.ts --baseline      # after a run of all: every listed state
bun apps/kira-space-gpui/specs/look/compare.ts --self-check    # also in check:phase
```

A run checks the states it draws; the third command also finds a listed state no spec drew, and a
dump of a state no longer listed. Set `KIRA_LOOK` to a directory for that command's `--dir`, or use
its default `node_modules/.cache/kira-look`.

Compared: box, visible box where clipped, background, border, radius, opacity, icon name and ink of
each paired node; string, position, truncation, and size, weight, family and colour per character
of each text, input values and placeholders included. Numbers within 1 px (hairlines and borders
within 0.25), colours that alpha took part in within one step, the rest exact. `baseline.md` groups
what differs and states how much each state measured. Shadows, outlines and gradients are not
measured. Read each rewritten dump before committing it.

### Before and after

To compare two runs without the committed dumps:

```sh
export KIRA_LOOK=$PWD/node_modules/.cache/kira-look
sh scripts/test-ui-gpui.sh --project=look && cp -r $KIRA_LOOK/gpui /tmp/look-before
# change, then
sh scripts/test-ui-gpui.sh --project=look
bun apps/kira-space-gpui/specs/look/compare.ts --before /tmp/look-before   # lists each changed value
```

## Tokens

Tokens come from `packages/theme/src/tokens.css`, included at compile time and read by name. Never copy a
colour, size or radius into Rust. Every new crate adds entries to `Cargo.lock`; never `cargo update`, always build
with `--locked` after the first resolve.

## Pins and licences

Pins live in `Cargo.toml`; why a crate is pinned or patched: [`gpui-ui.md`](../../docs/architecture/gpui-ui.md).
Patched crates are the published archives plus `patches/`
([editing them](../../docs/DEV_ENVIRONMENT.md)). `lint:licenses` covers the Rust graph. Fonts (Inter, JetBrains Mono) come from the Debian packages,
OFL-1.1; without them a line is printed and the system font is used.

## Disk

Every cargo call goes through `scripts/cargo.sh` (repo root): one target dir for all worktrees, default
`~/.cache/kira-cargo-target`. A further worktree
adds 3 MB for `check` and `lint`, and 75 MB per linked binary. Check `df -h` before a cold build. Below 2 GB free:
delete the target dir. A `--release` build needs its own dependency tree.
