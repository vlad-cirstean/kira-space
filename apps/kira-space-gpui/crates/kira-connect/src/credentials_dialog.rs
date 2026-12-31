//! "Update credentials": a pasted user and password, sent in one call. The backend reconnects.

use kira_ui::controls::inked;
use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, IntoElement, Render, Subscription, Window};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::text::t;
use kira_core::view::dialog_host::DialogView;
use kira_core::view::dialog_host::framed;
use kira_core::work::git_credential::Secret;
use kira_i18n::messages::catalog::studio;
use kira_query::client;
use kira_studio::Connections;
use kira_ui::controls::error_alert;
use kira_ui::mark::mark;
use kira_ui::overlay::DialogSize;
use kira_ui::tokens::colours;
use kira_wire::bridge::{CONNECTIONS_SERVICE_UPDATE_CREDENTIALS, ConnectionsCredentialsArgs};

use crate::dialogs::{Dialogs, guarded};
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

    fn close(&mut self, cx: &mut Context<Self>) {
        self.dialogs.update(cx, |d, cx| d.close_credentials(cx));
    }

    fn send(&mut self, username: Option<String>, password: Option<Secret>, cx: &mut Context<Self>) {
        let args = ConnectionsCredentialsArgs {
            id: self.id.clone(),
            username,
            password: password.map(|mut secret| secret.take()),
        };
        self.update.run(
            cx,
            |this| &mut this.update,
            |cx| {
                let call = client::call(CONNECTIONS_SERVICE_UPDATE_CREDENTIALS, (args,), cx);
                held(cx, call.wait(), |_, _| {})
            },
            |_, this, cx| {
                this.dialogs.update(cx, |d, cx| d.close_credentials(cx));
            },
        );
    }
}

impl DialogView for CredentialsDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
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
        let view = framed("credentials-update-dialog", title, cx);
        let mut view = guarded(view, Self::close, cx)
            .size(DialogSize::Md)
            .top(self.top)
            .dirty(self.panel.read(cx).typed(cx))
            .body(self.panel.clone());
        if live {
            view = view.body(mark(
                "credentials-update-live-note",
                inked(
                    colours::FG_SUBTLE,
                    t(cx, studio::PROJECT_CREDENTIALS_DIALOG_LIVE_NOTE_HINT, &[]),
                ),
            ));
        }
        for error in error_alert(
            "credentials-update-error",
            self.update.error().map(str::to_owned),
        ) {
            view = view.body(error);
        }
        view
    }
}
