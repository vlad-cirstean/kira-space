//! The server's switches, its command and its token. The switches act at once, past the dialog's
//! draft, and turning the server on is never silent.

use gpui::{
    App, Context, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window, div,
    px,
};
use kira_core::behaviour::action::AsyncAction;
use kira_core::clock::Clock;
use kira_core::settings::SettingsStore;
use kira_core::text::t;
use kira_editor::{EditorLanguage, FittedCode};
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, studio};
use kira_i18n::{Arg, format};
use kira_query::client::{self, Keep};
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::forms::form_switch;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::lengths;
use kira_wire::agentsvc::Info;
use kira_wire::bridge::{
    AGENT_SERVICE_INFO, DB_MCP_SERVICE_INSTALL_AGENT, DB_MCP_SERVICE_REGENERATE,
    DB_MCP_SERVICE_SET_ENABLED, DB_MCP_SERVICE_STATUS, DbMcpInstallResult, DbMcpSetEnabledArgs,
    DbMcpStatus, SETTINGS_SERVICE_SET, SettingsSetArgs,
};
use kira_wire::model::{DbMcpPatch, DbMcpSettings, SettingsPatch};

use super::{column, muted};

/// One of the pane's instant switches.
#[derive(Clone, Copy)]
enum Switch {
    Enabled,
    Preview,
    Exec,
    Focus,
}

impl Switch {
    const ALL: [Self; 4] = [Self::Enabled, Self::Preview, Self::Exec, Self::Focus];

    fn parts(self) -> (&'static str, Message, Message) {
        match self {
            Self::Enabled => (
                "settings-db-mcp-enabled",
                studio::SETTINGS_DB_MCP_ENABLE_LABEL,
                studio::SETTINGS_DB_MCP_ENABLE_DESCRIPTION,
            ),
            Self::Preview => (
                "settings-db-mcp-preview",
                studio::SETTINGS_DB_MCP_PREVIEW_LABEL,
                studio::SETTINGS_DB_MCP_PREVIEW_DESCRIPTION,
            ),
            Self::Exec => (
                "settings-db-mcp-exec",
                studio::SETTINGS_DB_MCP_EXEC_LABEL,
                studio::SETTINGS_DB_MCP_EXEC_DESCRIPTION,
            ),
            Self::Focus => (
                "settings-db-mcp-focus",
                studio::SETTINGS_DB_MCP_FOCUS_LABEL,
                studio::SETTINGS_DB_MCP_FOCUS_DESCRIPTION,
            ),
        }
    }

    fn on(self, settings: &DbMcpSettings) -> bool {
        match self {
            Self::Enabled => settings.server_enabled,
            Self::Preview => settings.preview_responses,
            Self::Exec => settings.exec_tool,
            Self::Focus => settings.focus_on_approval,
        }
    }

    fn patch(self, on: bool) -> DbMcpPatch {
        let mut patch = DbMcpPatch::default();
        match self {
            Self::Enabled => patch.server_enabled = Some(on),
            Self::Preview => patch.preview_responses = Some(on),
            Self::Exec => patch.exec_tool = Some(on),
            Self::Focus => patch.focus_on_approval = Some(on),
        }
        patch
    }
}

pub(super) struct ServerPane {
    status: DbMcpStatus,
    installed: Option<DbMcpInstallResult>,
    command: Option<(String, FittedCode)>,
    /// The chosen agent, which the registration lines name.
    agent: Option<Query<Info>>,
    reading: AsyncAction,
    /// One switch or button at a time; its failure is the pane's one error line.
    acting: AsyncAction,
    _subscriptions: Vec<Subscription>,
}

impl ServerPane {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let mut pane = Self {
            status: DbMcpStatus::default(),
            installed: None,
            command: None,
            agent: None,
            reading: AsyncAction::default(),
            acting: AsyncAction::default(),
            _subscriptions: vec![SettingsStore::observe(cx)],
        };
        pane.agent = Key::new(AGENT_SERVICE_INFO, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let followed = pane.agent.as_ref().map(|q| q.observe(cx));
        pane._subscriptions.extend(followed);
        pane.reading.run(
            cx,
            |this: &mut Self| &mut this.reading,
            |cx| client::call(DB_MCP_SERVICE_STATUS, [(); 0], cx).wait(),
            |status, this, _| this.status = status,
        );
        pane
    }

    fn flip(&mut self, switch: Switch, on: bool, cx: &mut Context<Self>) {
        if matches!(switch, Switch::Enabled) {
            self.acting.run(
                cx,
                |this: &mut Self| &mut this.acting,
                move |cx| {
                    let args = (DbMcpSetEnabledArgs { enabled: on },);
                    client::call(DB_MCP_SERVICE_SET_ENABLED, args, cx).wait()
                },
                move |status, this, cx| {
                    this.status = status;
                    this.installed = None;
                    let mut settings = SettingsStore::get(cx);
                    settings.db_mcp.server_enabled = on;
                    SettingsStore::apply(settings, cx);
                },
            );
            return;
        }
        let patch = SettingsPatch {
            db_mcp: Some(switch.patch(on)),
            ..SettingsPatch::default()
        };
        self.acting.run(
            cx,
            |this: &mut Self| &mut this.acting,
            move |cx| client::call(SETTINGS_SERVICE_SET, (SettingsSetArgs { patch },), cx).wait(),
            |settings, _, cx| SettingsStore::apply(settings, cx),
        );
    }

    fn regenerate(&mut self, cx: &mut Context<Self>) {
        self.acting.run(
            cx,
            |this: &mut Self| &mut this.acting,
            |cx| client::call(DB_MCP_SERVICE_REGENERATE, [(); 0], cx).wait(),
            |status, this, _| this.status = status,
        );
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        self.acting.run(
            cx,
            |this: &mut Self| &mut this.acting,
            |cx| client::call(DB_MCP_SERVICE_INSTALL_AGENT, [(); 0], cx).wait(),
            |result, this, _| this.installed = Some(result),
        );
    }

    fn switches(&self, settings: &DbMcpSettings, cx: &mut Context<Self>) -> Vec<gpui::Div> {
        Switch::ALL
            .into_iter()
            .map(|switch| {
                let (testid, label, description) = switch.parts();
                let label = t(cx, label, &[]);
                let pane = cx.weak_entity();
                let control = form_switch(testid, label.clone())
                    .checked(switch.on(settings))
                    .disabled(self.acting.pending())
                    .on_change(move |on, _, cx| {
                        pane.update(cx, |this, cx| this.flip(switch, on, cx)).ok();
                    });
                let mut words = div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(text(label))
                    .child(muted(t(cx, description, &[])));
                if matches!(switch, Switch::Enabled) {
                    words = words.child(mark(
                        "dbmcp-sessions-hint",
                        muted(t(cx, studio::SETTINGS_DB_MCP_SESSIONS_HINT, &[])),
                    ));
                }
                div()
                    .flex()
                    .gap(px(lengths::S_2))
                    .child(control)
                    .child(words)
            })
            .collect()
    }

    fn product(&self, cx: &App) -> Arg {
        let info = self.agent.as_ref().and_then(|q| q.state(cx).data);
        match info {
            Some(info) => info.product_label.clone().into(),
            None => t(cx, common::ORIGIN_AGENT_LABEL, &[]).into(),
        }
    }

    fn outcome(&self, cx: &App) -> Option<String> {
        let product = [("product", self.product(cx))];
        let result = self.installed.as_ref()?;
        match result.outcome.as_str() {
            "installed" => Some(t(cx, common::AGENT_REGISTERED_DESCRIPTION, &product)),
            "notFound" => Some(t(cx, common::AGENT_CLI_NOT_FOUND_ERROR, &product)),
            "installFailed" => {
                let [product] = product;
                let detail = [product, ("detail", result.detail.clone().into())];
                Some(t(cx, common::AGENT_REGISTRATION_REFUSED_ERROR, &detail))
            }
            _ => None,
        }
    }

    fn server(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let mut body = column();
        if !self.status.error.is_empty() {
            let error = alert(AlertVariant::Error).child(text(self.status.error.clone()));
            body = body.child(mark("db-mcp-error", error));
        } else if self.status.running {
            body = body.child(self.command_block(window, cx));
        }
        if self.status.running
            && let Some(expiry) = self.expiry(cx)
        {
            body = body.child(mark("db-mcp-token-expiry", muted(expiry)));
        }
        body
    }

    fn command_block(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let mut body = column();
        let command = self.status.command.clone();
        if command.is_empty() {
            let hint = muted(t(cx, studio::SETTINGS_DB_MCP_NO_TOKEN_HINT, &[]));
            body = body.child(mark("db-mcp-no-token", hint));
        } else {
            if self
                .command
                .as_ref()
                .is_none_or(|(held, _)| *held != command)
            {
                let code = FittedCode::new(
                    "db-mcp-command",
                    EditorLanguage::Text,
                    command.clone(),
                    t(cx, common::FIELD_COMMAND_LABEL, &[]),
                    window,
                    cx,
                );
                self.command = Some((command, code));
            }
            if let Some((_, code)) = &self.command {
                body = body.child(code.element(cx));
            }
            let label = if self.status.agent_available {
                common::REGISTER_WITH_AGENT_LABEL
            } else {
                studio::SETTINGS_DB_MCP_COPY_COMMAND_ABOVE_LABEL
            };
            let label = t(cx, label, &[("product", self.product(cx))]);
            body = body.child(self.button("db-mcp-install-button", label, Self::install, cx));
            if let Some(outcome) = self.outcome(cx) {
                body = body.child(mark("db-mcp-install-outcome", muted(outcome)));
            }
        }
        let label = t(cx, studio::SETTINGS_DB_MCP_REGENERATE_LABEL, &[]);
        body.child(self.button("db-mcp-regenerate-button", label, Self::regenerate, cx))
    }

    fn button(
        &self,
        testid: &'static str,
        label: String,
        press: fn(&mut Self, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let pane = cx.weak_entity();
        let button = action_button(testid)
            .label(label)
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .pending(self.acting.pending())
            .on_press(move |_, cx| {
                pane.update(cx, press).ok();
            });
        div().flex().child(button)
    }

    /// "Expired" rather than a date that looks fine.
    fn expiry(&self, cx: &App) -> Option<String> {
        let now = Clock::now(cx);
        let mut at = now;
        // The clock's type parses the time; the crate that names it is not a dependency here.
        self.status
            .expires_at
            .parse()
            .map(|parsed| at = parsed)
            .ok()?;
        if at <= now {
            return Some(t(cx, studio::SETTINGS_DB_MCP_TOKEN_EXPIRED_BODY, &[]));
        }
        let date = format::date_time(Clock::locale(cx), at.as_millisecond(), &Clock::zone(cx))?;
        let date = [("date", date.into())];
        Some(t(cx, studio::SETTINGS_DB_MCP_TOKEN_VALID_BODY, &date))
    }
}

impl Render for ServerPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = SettingsStore::get(cx).db_mcp;
        let mut body = column().children(self.switches(&settings, cx));
        if settings.server_enabled {
            body = body.child(self.server(window, cx));
        }
        if let Some(error) = self.acting.error() {
            let error = alert(AlertVariant::Error).child(text(error.to_owned()));
            body = body.child(mark("settings-action-error", error));
        }
        body
    }
}
