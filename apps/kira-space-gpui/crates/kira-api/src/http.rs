//! The `http-request` tab: its stored state and its view's dialogs.

mod body;
mod compare;
mod dialogs;
mod edit_raw;
mod history;
mod pane;
mod raw;
mod response;
mod send;
mod settings;
mod status;
mod tables;
mod view;

use std::marker::PhantomData;

use gpui::{App, Context, Window};
use kira_core::text::t;
use kira_i18n::messages::catalog::studio;
use kira_studio::api::request::HttpState;
use kira_studio::api::url::split;
use kira_wire::Json;

pub(crate) use dialogs::{Draft, SaveAs, host_of, open_dynamic_values, open_import, open_save};
pub(crate) use pane::segmented;
pub(crate) use send::{unresolved, unresolved_hint};
pub(crate) use view::HttpView;

use crate::request::{RequestDoc, RequestKind};
use crate::tabs::HTTP;

/// Saves an unbound request under a name and place the person picks.
pub(super) fn open_save_as(
    view: &mut HttpView,
    done: Option<async_channel::Sender<bool>>,
    window: &mut Window,
    cx: &mut Context<HttpView>,
) {
    let weak = cx.weak_entity();
    let save = dialogs::SaveAs {
        draft: dialogs::Draft::Http(Box::new(view.state.saved())),
        name: view.title(cx),
        bind: Box::new(move |item_id, name, window, cx| {
            weak.update(cx, |view, cx| view.bind_saved(item_id, name, window, cx))
                .ok();
        }),
        done,
    };
    let key = view.win_key.clone();
    // The close question's dialog is still closing: open after it.
    window.defer(cx, move |window, cx| {
        dialogs::open_save(&key, save, window, cx)
    });
}

pub(crate) type HttpKind = RequestKind<HttpState>;

pub(crate) const HTTP_KIND: HttpKind = RequestKind(PhantomData);

/// The name, else the URL's path or host, else the text as typed.
pub(crate) fn title_of(name: &str, url_text: &str, cx: &App) -> String {
    if !name.is_empty() {
        return name.to_owned();
    }
    let trimmed = url_text.trim();
    if trimmed.is_empty() {
        return t(cx, studio::API_COMMON_NEW_REQUEST_LABEL, &[]);
    }
    let base = split(trimmed).0;
    let parsed = if base.contains("://") {
        url::Url::parse(base)
    } else {
        url::Url::parse(&format!("http://{base}"))
    };
    if let Ok(parsed) = parsed {
        if parsed.path().len() > 1 {
            return parsed.path().replace("%7B", "{").replace("%7D", "}");
        }
        if let Some(host) = parsed.host_str() {
            return match parsed.port() {
                Some(port) => format!("{host}:{port}"),
                None => host.to_owned(),
            };
        }
    }
    trimmed.to_owned()
}

impl RequestDoc for HttpState {
    const KIND: &'static str = HTTP;
    const ICON: &'static str = "globe";

    fn settle(self) -> Self {
        HttpState::settle(self)
    }

    fn unbind(&mut self) {
        self.item_id = None;
    }

    fn title_of(state: &Json, cx: &App) -> String {
        let text = |key: &str| state.get(key).and_then(Json::as_str).unwrap_or_default();
        title_of(text("name"), text("url"), cx)
    }
}
