# GPUI UI crates

Rust crates of the GPUI app (`apps/kira-space-gpui`). Backend stays Go (`gpui-backend.md`), so the Rust side
needs UI, text, terminal and format crates only.

## Freeze

`kira-ui`, `kira-core` and `kira-query` are frozen. Only one owner agent changes them. A slice sends it each request as:
need, slice, proposed signature.

## Dependencies

Workspace `Cargo.lock` is frozen after P960. Cargo writes only used crates, so a crate with no consumer
cannot be locked early. Every crate a later phase needs is listed here. The lock's owner adds it in one
commit before the wave that uses it, together with the skeleton that consumes it.

Licence is read from the crate's `Cargo.toml` and checked per feature used. All are fully open source.
No dual-licensed edition, no non-commercial tier, no feature gated behind a paid tier.

| Crate | Version | Licence | Feature | Consumer | Lock |
|---|---|---|---|---|---|
| `gpui`, `gpui_platform` | `=0.3.0` | Apache-2.0 | `font-kit`, `x11` | every UI crate | locked |
| `gpui_renderer_wgpu` | `=0.3.0` | Apache-2.0 | none | tier B capture | locked |
| `gpui-component` | `=1.1.0` (vendored patch) | Apache-2.0 | `tree-sitter-{bash,go,html,javascript,markdown,proto,python,rust,sql,tsx,typescript,yaml}`, JSON in the base feature | `kira-ui`, `kira-editor` | locked |
| `gpui-kit-assets` | `=1.1.0` | Apache-2.0 | none | `kira-gallery` bin, `kira-app` | locked |
| `swr-core`, `swr-gpui` | `=0.4.1` | MIT OR Apache-2.0 | none | `kira-query` | locked |
| `icu_decimal` | `=2.4.0` | Unicode-3.0 | `ryu` | `kira-i18n` number text | locked |
| `icu_datetime`, `icu_list`, `icu_locale_core` | `=2.4.0` | Unicode-3.0 | none | `kira-i18n` date and list text | locked |
| `jiff` | `=1.1.1` | Unlicense OR MIT | none | `kira-i18n` zones, `kira-core` clock | locked |
| `sys-locale` | `=0.3.2` | MIT OR Apache-2.0 | none | `kira-i18n` locale read | locked |
| `flatbuffers` | `=25.9.23` | Apache-2.0 | none | `kira-wire` engine and graph readers | locked |
| `uuid` | `=1.29.3` | Apache-2.0 OR MIT | `v4` | `kira-core` ids | locked |
| `async-channel` | `2.5.0` | Apache-2.0 OR MIT | none | `kira-backend`, terminal, windows | locked |
| `alacritty_terminal` | `=0.26.0` | Apache-2.0 | none | `kira-terminal` (wave 1, stream 3) | example pins |
| `merman` | `=0.13.1` | MIT OR Apache-2.0 | `parity-svg` | `kira-markdown` diagrams | locked |
| `roxmltree` | `0.21` | MIT OR Apache-2.0 | none | `kira-markdown` diagram SVG, `kira-studio` XML beautify | locked |
| `url` | `2.5` | MIT OR Apache-2.0 | none | `kira-api` address display | locked |
| `global-hotkey` | `=0.11.0` | Apache-2.0 OR MIT | none | shortcut and capture (M7) | example pins |
| `x11rb` | `0.13.2` | MIT OR Apache-2.0 | `xtest` | tier B window specs, Linux only | example pins |
| `tree-sitter`, `tree-sitter-sequel` | `=0.27.3`, `=0.3.13` | MIT | none | `kira-editor` SQL highlight (wave 1, stream 2) | example pins |
| `similar` | `=2.7.0` | Apache-2.0 | none | `kira-editor` diff | example pins |
| `lsp-types` | `=0.97.0` | MIT | none | `kira-editor` completion and hover shapes | example pins |
| `base64` | `0.23.1` | MIT OR Apache-2.0 | none | `kira-grid` cell and clipboard text | example pins |
| `ureq` | `3.6.0` | MIT OR Apache-2.0 | none | spike only, not for a product crate | example pins |
| `libc` | `0.2` | MIT OR Apache-2.0 | none | `kira-terminal` PTY calls | example pins |
| `hdrhistogram` | `7` | MIT OR Apache-2.0 | none | `harness` latency checks | locked |

"Example pins": version resolved by the spike crate under `examples/`, same `Cargo.lock`. A product crate that
takes it moves the line into `[workspace.dependencies]` in the commit that adds the consumer.

Not needed, and why:

| Need | Decision |
|---|---|
| HTTP, gRPC, curl import (`kira-api`) | Go sidecar runs them. No Rust client crate |
| Notifications, clipboard, open-file, drop, wake | `gpui` platform calls |
| Tray icon | Not used today |
| Rich-text notes, native Mermaid editing | Owner decision Q4: Markdown text, diagram source and "Open in browser" |
| `rust-i18n` | Serves `gpui-component` texts only. Our catalog has plural forms it lacks |
| `cx-query-gpui` | 0.1 release, 24 downloads; `swr` covers the need |
