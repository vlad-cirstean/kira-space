//! Every write of the Variables tab: the edit builders and the calls that send them.

use gpui::{App, Context};
use kira_core::dialogs::confirm::{Choice, Question, Tone};
use kira_core::view::overlays::OverlayRegistry;
use kira_query::client::{self, Call, CallError};
use kira_query::error::error_text;
use kira_studio::environments::matrix::Owner;
use kira_wire::bridge::{
    ApiConfigView, ApiUnlockArgs, ApiUnlockResult, ENVIRONMENTS_SERVICE_CREATE,
    ENVIRONMENTS_SERVICE_DELETE, ENVIRONMENTS_SERVICE_DUPLICATE, ENVIRONMENTS_SERVICE_REORDER,
    ENVIRONMENTS_SERVICE_SET_ACTIVE, EnvironmentsCreateArgs, EnvironmentsIdArgs,
    EnvironmentsReorderArgs, VARIABLES_EDIT_SERVICE_EDIT, VARIABLES_EDIT_SERVICE_UNLOCK,
    VariablesEditArgs,
};
use kira_wire::environments::VariableEdit;
use kira_wire::model::Environment;
use url::Url;

use super::data::refresh;

pub(crate) fn edit(owner: &Owner, name: &str, op: &str) -> VariableEdit {
    VariableEdit {
        scope: owner.scope.0.to_string(),
        owner_id: owner.id.clone(),
        op: op.to_owned(),
        name: name.to_owned(),
        ..VariableEdit::default()
    }
}

/// Awaits `call`; `done` gets the answer, then the reads are asked again.
pub(crate) fn run<V: 'static, R: serde::de::DeserializeOwned + 'static>(
    call: Call<R>,
    cx: &mut Context<V>,
    done: impl FnOnce(&mut V, Result<R, CallError>, &mut Context<V>) + 'static,
) {
    cx.spawn(async move |this, cx| {
        let result = call.wait().await;
        this.update(cx, |view, cx| {
            refresh(cx);
            done(view, result, cx);
            cx.notify();
        })
        .ok();
    })
    .detach();
}

/// A view with a strip for the last failed write.
pub(crate) trait ShowsError: 'static {
    fn show_error(&mut self, error: Option<String>);
}

/// [`run`] for a write whose only outcome is that strip.
pub(crate) fn report<V: ShowsError, R: serde::de::DeserializeOwned + 'static>(
    call: Call<R>,
    cx: &mut Context<V>,
) {
    run(call, cx, |view, result, _| {
        view.show_error(result.err().map(|e| error_text(&e)));
    });
}

/// Secret values travel in `edits` only: a plain call, so nothing caches them.
pub(crate) fn send(edits: Vec<VariableEdit>, cx: &App) -> Call<ApiConfigView> {
    client::call(
        VARIABLES_EDIT_SERVICE_EDIT,
        (VariablesEditArgs { edits },),
        cx,
    )
}

pub(crate) fn unlock(edits: Vec<VariableEdit>, cx: &App) -> Call<ApiUnlockResult> {
    let args = ApiUnlockArgs {
        edits,
        confirmed: true,
    };
    client::call(VARIABLES_EDIT_SERVICE_UNLOCK, (args,), cx)
}

pub(crate) fn create_environment(name: String, cx: &App) -> Call<Environment> {
    let args = EnvironmentsCreateArgs {
        name,
        description: String::new(),
        color: "none".to_owned(),
    };
    client::call(ENVIRONMENTS_SERVICE_CREATE, (args,), cx)
}

pub(crate) fn duplicate_environment(id: String, cx: &App) -> Call<Environment> {
    client::call(
        ENVIRONMENTS_SERVICE_DUPLICATE,
        (EnvironmentsIdArgs { id },),
        cx,
    )
}

pub(crate) fn delete_environment(id: String, cx: &App) -> Call<()> {
    client::call(
        ENVIRONMENTS_SERVICE_DELETE,
        (EnvironmentsIdArgs { id },),
        cx,
    )
}

pub(crate) fn reorder_environments(ids: Vec<String>, cx: &App) -> Call<()> {
    client::call(
        ENVIRONMENTS_SERVICE_REORDER,
        (EnvironmentsReorderArgs { ids },),
        cx,
    )
}

/// An empty id is none.
pub(crate) fn set_active_environment(id: String, cx: &App) -> Call<()> {
    client::call(
        ENVIRONMENTS_SERVICE_SET_ACTIVE,
        (EnvironmentsIdArgs { id },),
        cx,
    )
}

/// Asks `question`; `yes` runs on confirm.
pub(crate) fn confirm<V: 'static>(
    question: (String, String, String, Tone),
    cx: &mut Context<V>,
    window: gpui::AnyWindowHandle,
    yes: impl FnOnce(&mut V, &mut Context<V>) + 'static,
) {
    let Some(dialog) = OverlayRegistry::of(window.window_id(), cx).map(|o| o.confirm) else {
        return;
    };
    let (title, message, confirm_label, tone) = question;
    let question = Question {
        title,
        message,
        confirm_label,
        tone,
        secondary_label: String::new(),
        run: None,
    };
    let weak = cx.weak_entity();
    dialog.update(cx, |dialog, cx| {
        dialog.ask(
            question,
            move |choice, cx| {
                if choice == Choice::Confirm {
                    weak.update(cx, yes).ok();
                }
            },
            cx,
        );
    });
}

/// The host a secret shared with agents most likely belongs to: the first base-URL-like variable
/// that parses as an http(s) URL. Plain http off loopback keeps its scheme.
pub(crate) fn default_agent_hosts<'a>(
    variables: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Vec<String> {
    const NAMES: [&str; 6] = ["base_url", "baseUrl", "baseURL", "api_url", "host", "url"];
    for (name, value) in variables {
        if !NAMES.contains(&name) || value.is_empty() {
            continue;
        }
        let Ok(url) = Url::parse(value) else {
            continue;
        };
        let Some(host) = url.host_str() else {
            continue;
        };
        let host = url
            .port()
            .map_or_else(|| host.to_owned(), |port| format!("{host}:{port}"));
        match url.scheme() {
            "https" => return vec![host],
            "http" => {
                let loopback = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
                return vec![if loopback {
                    host
                } else {
                    format!("http://{host}")
                }];
            }
            _ => {}
        }
    }
    Vec::new()
}
