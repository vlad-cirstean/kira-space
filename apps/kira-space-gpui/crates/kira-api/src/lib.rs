//! HTTP and gRPC requests, their collections and environments.

// Declared ahead of their first use: Cargo denies an unused dependency.
use async_channel as _;
use base64 as _;
use gpui as _;
use gpui_component as _;
use kira_editor as _;
use kira_i18n as _;
use kira_query as _;
use kira_studio as _;
use kira_ui as _;
use kira_wire as _;
use serde as _;
use serde_json as _;
use url as _;

use kira_core::slices::Slice;

pub struct ApiSlice;

impl Slice for ApiSlice {
    fn name(&self) -> &'static str {
        "api"
    }
}
