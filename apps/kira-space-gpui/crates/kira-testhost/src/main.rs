//! The in-process GPUI host of the UI specs: a view in a test window, driven by JSON lines. The
//! protocol is in `docs/architecture/gpui-testing.md`.

use anyhow as _;
use async_channel as _;
use base64 as _;
use gpui as _;
use gpui_component as _;
use gpui_kit_assets as _;
use gpui_platform as _;
#[cfg(target_os = "linux")]
use gpui_renderer_wgpu as _;
use grid as _;
use harness as _;
use kira_backend as _;
use kira_ui as _;
use kira_wire as _;
use log as _;
use serde as _;
use serde_json as _;

fn main() {
    eprintln!("kira-testhost: the protocol is not served yet");
    std::process::exit(2);
}
