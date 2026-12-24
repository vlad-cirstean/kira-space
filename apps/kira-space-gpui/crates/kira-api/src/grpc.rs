//! The `grpc-request` tab: its stored state and its view's dialogs.

mod call;
mod history;
mod pane;
mod response;
mod schema;
mod view;

use std::marker::PhantomData;

use gpui::{App, Context, Window};
use kira_core::text::t;
use kira_i18n::messages::catalog::shared;
use kira_studio::api::grpc::GrpcState;
use kira_wire::Json;

pub(crate) use view::GrpcView;

use crate::request::{RequestDoc, RequestKind, RequestView as _};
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
        let text = |key: &str| state.get(key).and_then(Json::as_str).unwrap_or_default();
        title_of(
            text("name"),
            text("service"),
            text("method"),
            text("target"),
            cx,
        )
    }
}

/// Saves an unbound request under a name and place the person picks.
fn open_save_as(
    view: &mut GrpcView,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut Context<GrpcView>,
) {
    let weak = cx.weak_entity();
    let save = crate::http::SaveAs {
        draft: crate::http::Draft::Grpc(Box::new(view.state.saved())),
        name: view.title(cx),
        bind: Box::new(move |item_id, name, window, cx| {
            weak.update(cx, |view, cx| view.bind_saved(item_id, name, window, cx))
                .ok();
        }),
        done,
    };
    let key = view.win_key().to_owned();
    // The close question's dialog is still closing: open after it.
    window.defer(cx, move |window, cx| {
        crate::http::open_save(&key, save, window, cx)
    });
}
