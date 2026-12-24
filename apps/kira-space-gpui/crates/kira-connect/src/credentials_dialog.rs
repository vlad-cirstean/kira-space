//! "Update credentials": a pasted user and password, sent in one call. The backend reconnects.

use std::rc::Rc;

use gpui::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window, div,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_studio::Connections;
use kira_ui::controls::{AlertVariant, alert};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::colours;
use kira_wire::bridge::{CONNECTIONS_SERVICE_UPDATE_CREDENTIALS, ConnectionsCredentialsArgs};

use crate::dialogs::{Dialogs, Layered};
use crate::paste_panel::{Apply, PastePanel};

pub(crate) struct CredentialsDialog {
    dialogs: Entity<Dialogs>,
    connections: Entity<Connections>,
    id: String,
    panel: Entity<PastePanel>,
    update: AsyncAction,
    top: bool,
    _subscription: Subscription,
}

impl CredentialsDialog {
    pub(crate) fn new(
        dialogs: Entity<Dialogs>,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let connections = Connections::shared(cx);
        let kind = connections
            .read(cx)
            .record(&id)
            .map(|r| r.kind.clone())
            .unwrap_or_default();
        let this = cx.entity().downgrade();
        let apply: Apply = Rc::new(move |username, password, cx| {
            this.update(cx, |this, cx| this.send(username, password, cx))
                .ok();
        });
        let panel = cx.new(|cx| PastePanel::new(kind, apply, window, cx));
        let subscription = cx.observe(&connections, |_, _, cx| cx.notify());
        Self {
            dialogs,
            connections,
            id,
            panel,
            update: AsyncAction::default(),
            top: true,
            _subscription: subscription,
        }
    }

    fn send(&mut self, username: Option<String>, password: Option<String>, cx: &mut Context<Self>) {
        let args = ConnectionsCredentialsArgs {
            id: self.id.clone(),
            username,
            password,
        };
        self.update.run(
            cx,
            |this| &mut this.update,
            |cx| client::call(CONNECTIONS_SERVICE_UPDATE_CREDENTIALS, (args,), cx).wait(),
            |_, this, cx| {
                this.dialogs.update(cx, |d, cx| d.close_credentials(cx));
            },
        );
    }
}

impl Layered for CredentialsDialog {
    fn top(&mut self) -> &mut bool {
        &mut self.top
    }
}

impl Render for CredentialsDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let connections = self.connections.read(cx);
        let name = connections
            .record(&self.id)
            .map(|r| r.name.clone())
            .unwrap_or_default();
        let live = connections.status(&self.id) == "connected";
        let title = t(
            cx,
            studio::PROJECT_CREDENTIALS_DIALOG_TITLE,
            &[("name", name.into())],
        );
        let dialogs = self.dialogs.clone();
        let mut view = dialog(
            "credentials-update-dialog",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .size(DialogSize::Md)
        .top(self.top)
        .keep_on_outside_click()
        .on_close(move |_, cx| dialogs.update(cx, |d, cx| d.close_credentials(cx)))
        .body(self.panel.clone());
        if live {
            view = view.body(mark(
                "credentials-update-live-note",
                div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
                    cx,
                    studio::PROJECT_CREDENTIALS_DIALOG_LIVE_NOTE_HINT,
                    &[],
                ))),
            ));
        }
        if let Some(error) = self.update.error() {
            view = view.body(mark(
                "credentials-update-error",
                alert(AlertVariant::Error).child(text(error.to_owned())),
            ));
        }
        view
    }
}
