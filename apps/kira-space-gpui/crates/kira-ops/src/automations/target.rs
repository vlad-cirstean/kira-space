//! The task and branch a schedule targets: app state, saved apart from the run file.

use gpui::{Context, IntoElement, ParentElement as _, Render, Subscription, Window, div};
use kira_core::text::t;
use kira_core::view::dialog_host::DialogView;
use kira_i18n::messages::catalog::{automations as msg, common};
use kira_query::client;
use kira_query::error::error_text;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_wire::bridge as b;
use kira_wire::scriptruns::{Preview, RunArgs};
use kira_wire::scripts::SetScheduleTargetArgs;

use super::ade::{Pick, ade_fields};
use super::data::Automations;
use super::dialogs::Dialogs;
use super::flow::Win;
use super::host::{Slot, close};

pub(crate) struct TargetDialog {
    win: Win,
    script_id: String,
    name: String,
    task_id: String,
    branch_id: String,
    preview: Option<Preview>,
    error: Option<String>,
    saving: bool,
    top: bool,
    _watch: Subscription,
}

impl DialogView for TargetDialog {
    fn set_top(&mut self, top: bool) {
        self.top = top;
    }
}

impl Slot for TargetDialog {
    type Key = String;

    fn wanted(dialogs: &Dialogs) -> Option<String> {
        dialogs.target.clone()
    }

    fn clear(dialogs: &mut Dialogs) {
        dialogs.target = None;
    }

    fn build(script_id: String, win: &Win, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let store = Automations::of(cx);
        let script = store.read(cx).script(&script_id, cx);
        let name = script.map(|s| s.name.clone()).unwrap_or_default();
        let schedule = script.and_then(|s| s.schedule.clone()).unwrap_or_default();
        let watch = cx.observe(&store, |this, _, cx| this.ask_preview(cx));
        cx.defer_in(window, |this, _, cx| this.ask_preview(cx));
        Self {
            win: win.clone(),
            script_id,
            name,
            task_id: schedule.task_id,
            branch_id: schedule.branch_id,
            preview: None,
            error: None,
            saving: false,
            top: true,
            _watch: watch,
        }
    }
}

impl TargetDialog {
    fn ask_preview(&mut self, cx: &mut Context<Self>) {
        let args = RunArgs {
            script_id: self.script_id.clone(),
            task_id: self.task_id.clone(),
            branch_id: self.branch_id.clone(),
            list_tasks: true,
            ..RunArgs::default()
        };
        let asked = (self.task_id.clone(), self.branch_id.clone());
        let call = client::call(b::SCRIPT_RUNS_SERVICE_PREVIEW, (args,), cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if asked != (this.task_id.clone(), this.branch_id.clone()) {
                    return;
                }
                match result {
                    Ok(preview) => this.preview = Some(preview),
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn picked(&mut self, pick: Pick, cx: &mut Context<Self>) {
        match pick {
            Pick::Task(id) => {
                if self.task_id != id {
                    self.branch_id.clear();
                }
                self.task_id = id;
            }
            Pick::Branch(id) => self.branch_id = id,
        }
        self.error = None;
        self.ask_preview(cx);
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        close::<Self>(&Dialogs::of(&self.win.key, cx), cx);
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let args = SetScheduleTargetArgs {
            id: self.script_id.clone(),
            task_id: self.task_id.clone(),
            branch_id: self.branch_id.clone(),
        };
        let call = client::call(b::CUSTOM_SCRIPTS_SERVICE_SET_SCHEDULE_TARGET, (args,), cx);
        self.saving = true;
        self.error = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                this.saving = false;
                match result {
                    Ok(_) => this.close(cx),
                    Err(error) => this.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for TargetDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = t(cx, msg::TARGET_TITLE, &[("name", self.name.clone().into())]);
        let (close, save) = (cx.weak_entity(), cx.weak_entity());
        let mut surface = dialog(
            "schedule-target-dialog",
            title,
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("schedule-target-close")
        .size(DialogSize::Sm)
        .top(self.top)
        .on_close(move |_, cx| {
            close.update(cx, |this, cx| this.close(cx)).ok();
        })
        .body(div().child(text(t(cx, msg::TARGET_HINT, &[]))));
        if let Some(preview) = &self.preview
            && let Some(fields) = ade_fields(
                &preview.needs,
                preview.ade.as_ref(),
                &self.task_id,
                &self.branch_id,
                Self::picked,
                cx,
            )
        {
            surface = surface.body(fields);
        }
        if let Some(error) = &self.error {
            surface = surface.body(mark(
                "schedule-target-error",
                alert(AlertVariant::Error).child(text(error.clone())),
            ));
        }
        surface.footer(
            action_button("schedule-target-save")
                .label(t(cx, common::ACTION_SAVE_LABEL, &[]))
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .pending(self.saving)
                .on_press(move |_, cx| {
                    save.update(cx, |this, cx| this.save(cx)).ok();
                }),
        )
    }
}
