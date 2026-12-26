//! Which scripts an agent on the server may list and run. The switch edits the script's run file.

use gpui::{
    AnyElement, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _,
    Subscription, Window,
};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::scripts::CustomScripts;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, studio};
use kira_query::client;
use kira_ui::Space;
use kira_ui::column;
use kira_ui::controls::{BadgeVariant, badge, error_alert};
use kira_ui::controls::{CardVariant, InlineKind, card, field_help, hint, inline_state};
use kira_ui::forms::{field_legend, form_switch};
use kira_ui::mark::{mark, text};
use kira_wire::bridge::{
    CUSTOM_SCRIPTS_SERVICE_FILE, CUSTOM_SCRIPTS_SERVICE_FORM, CUSTOM_SCRIPTS_SERVICE_SAVE_FILE,
};
use kira_wire::scripts::{CustomScript, FileArgs, FormArgs, SaveFileArgs};

use super::row;

pub(super) struct ScriptsPane {
    store: Option<Entity<CustomScripts>>,
    toggle: AsyncAction,
    /// A run file the form refused; the save never ran.
    refusal: Option<String>,
    _subscription: Option<Subscription>,
}

impl ScriptsPane {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        let store = Shared::<CustomScripts>::try_get(cx);
        let subscription = store
            .as_ref()
            .map(|store| cx.observe(store, |_, _, cx| cx.notify()));
        Self {
            store,
            toggle: AsyncAction::default(),
            refusal: None,
            _subscription: subscription,
        }
    }

    /// Reads the run file, applies the edit and saves on the hash read.
    fn expose(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        let file = format!("{id}.yaml");
        self.refusal = None;
        self.toggle.run(
            cx,
            |this: &mut Self| &mut this.toggle,
            |cx| {
                let expose = cx.spawn(async move |_, cx| {
                    let read = FileArgs { file: file.clone() };
                    let view = cx
                        .update(|cx| client::call(CUSTOM_SCRIPTS_SERVICE_FILE, (read,), cx))
                        .wait()
                        .await?;
                    let edit = kira_wire::configfs::Edit {
                        path: vec!["mcp".into(), "enabled".into()],
                        value: on.into(),
                        unset: false,
                    };
                    let form = FormArgs {
                        file: file.clone(),
                        text: view.text,
                        edits: vec![edit],
                    };
                    let result = cx
                        .update(|cx| client::call(CUSTOM_SCRIPTS_SERVICE_FORM, (form,), cx))
                        .wait()
                        .await?;
                    if let Some(problem) = result.problem {
                        return Ok(Some(problem.message));
                    }
                    let save = SaveFileArgs {
                        file,
                        text: result.text,
                        base_hash: view.hash,
                    };
                    cx.update(|cx| client::call(CUSTOM_SCRIPTS_SERVICE_SAVE_FILE, (save,), cx))
                        .wait()
                        .await?;
                    Ok(None)
                });
                held(cx, expose, |_, _| {})
            },
            |refusal, this, _| this.refusal = refusal,
        );
    }

    fn script(&self, script: &CustomScript, cx: &mut Context<Self>) -> AnyElement {
        let access = script.mcp.clone().unwrap_or_default();
        let mut words = column(Space::S1).child(text(script.name.clone()));
        if access.enabled {
            let message = if access.run == "allow" {
                studio::SETTINGS_DB_MCP_SCRIPTS_ALLOW_STATUS
            } else {
                studio::SETTINGS_DB_MCP_SCRIPTS_PROMPT_STATUS
            };
            words = words.child(field_help(t(cx, message, &[])).min_w_0());
        }
        let mut controls = kira_ui::row(Space::S3);
        if access.enabled && access.mode == "long" {
            let long = badge(format!("db-mcp-script-long-{}", script.id)).label(t(
                cx,
                studio::SETTINGS_DB_MCP_SCRIPTS_LONG_STATUS,
                &[],
            ));
            controls = controls.child(long);
        }
        let (variant, status) = if access.enabled {
            (BadgeVariant::Ok, studio::SETTINGS_DB_MCP_EXPOSED_STATUS)
        } else {
            (BadgeVariant::Default, common::OFF_STATUS)
        };
        let state = badge(format!("db-mcp-script-{}", script.id))
            .variant(variant)
            .label(t(cx, status, &[]));
        let name = [("name", script.name.clone().into())];
        let aria = t(cx, studio::SETTINGS_DB_MCP_SCRIPTS_TOGGLE_ARIA, &name);
        let pane = cx.weak_entity();
        let id = script.id.clone();
        let switch = form_switch(format!("db-mcp-script-toggle-{}", script.id), aria)
            .checked(access.enabled)
            .disabled(self.toggle.pending())
            .on_change(move |on, _, cx| {
                pane.update(cx, |this, cx| this.expose(&id, on, cx)).ok();
            });
        let controls = controls.child(state).child(switch);
        mark(
            format!("db-mcp-script-row-{}", script.id),
            row(words, controls, cx),
        )
        .into_any_element()
    }
}

impl Render for ScriptsPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scripts: Vec<CustomScript> = self
            .store
            .as_ref()
            .map(|store| {
                let held = store.read(cx).scripts().iter();
                held.filter(|s| s.kind != "smart").cloned().collect()
            })
            .unwrap_or_default();
        let intro = hint(t(
            cx,
            studio::SETTINGS_DB_MCP_SCRIPTS_INTRO_DESCRIPTION,
            &[],
        ))
        .min_w_0();
        let mut body = column(Space::S6).min_w_0().child(intro);
        if scripts.is_empty() {
            let words = t(cx, common::SCRIPTS_NONE_EMPTY, &[]);
            let empty = inline_state(InlineKind::Empty)
                .marked("db-mcp-scripts-empty")
                .child(text(words));
            body = body.child(empty);
        } else {
            let rows: Vec<AnyElement> = scripts.iter().map(|s| self.script(s, cx)).collect();
            let list = mark("db-mcp-scripts-list", column(Space::S0).children(rows));
            body = body.child(card(CardVariant::List).child(list));
        }
        let failed = self.toggle.error().map(str::to_owned);
        body = body.children(error_alert(
            "db-mcp-scripts-error",
            failed.or_else(|| self.refusal.clone()),
        ));
        let legend = field_legend(t(cx, common::MODULE_SCRIPTS_LABEL, &[]));
        column(Space::S0).min_w_0().child(legend).child(body)
    }
}
