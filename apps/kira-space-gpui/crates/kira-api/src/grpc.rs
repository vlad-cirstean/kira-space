//! The `grpc-request` tab: its stored state and its view's dialogs.

mod call;
mod history;
mod pane;
mod response;
mod schema;
mod view;

use std::marker::PhantomData;

use gpui::App;
use kira_core::text::t;
use kira_i18n::messages::catalog::shared;
use kira_studio::api::grpc::GrpcState;
use kira_wire::Json;

pub(crate) use view::GrpcView;

use crate::request::{RequestDoc, RequestKind, text_of};
use crate::tabs::GRPC;

pub(crate) type GrpcKind = RequestKind<GrpcState>;

pub(crate) const GRPC_KIND: GrpcKind = RequestKind(PhantomData);

/// The saved name, else `Service/Method`, else the target.
pub(crate) fn title_of(name: &str, service: &str, method: &str, target: &str, cx: &App) -> String {
    if !name.is_empty() {
        name.to_owned()
    } else if !service.is_empty() && !method.is_empty() {
        format!("{service}/{method}")
    } else if !target.is_empty() {
        target.to_owned()
    } else {
        t(cx, shared::GRPC_NEW_REQUEST_TITLE, &[])
    }
}

impl RequestDoc for GrpcState {
    const KIND: &'static str = GRPC;
    const ICON: &'static str = "symbol-interface";

    fn unbind(&mut self) {
        self.item_id = None;
    }

    fn title_of(state: &Json, cx: &App) -> String {
        let text = |key| text_of(state, key);
        title_of(
            text("name"),
            text("service"),
            text("method"),
            text("target"),
            cx,
        )
    }
}
