use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    Styled as _, Window, div, px,
};
use kira_core::restore::{Row, RowState};
use kira_core::tabs::OpenTab;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space, workbench};
use kira_ui::controls::{
    AlertVariant, ButtonSize, ButtonVariant, SpinnerIcon, action_button, alert, badge, spinner,
};
use kira_ui::forms::form_checkbox;
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{DialogSize, dialog};
use kira_ui::tokens::{colours, lengths};
use kira_wire::ade::AgentChoice;
use kira_wire::scriptruns::{RestoreChoice, RestoreItem};
use kira_wire::sessionrestore::{self, DockerChoice, State};

use super::RestoreHost;
use super::rows;

/// The tab of a restored run that has no terminal.
pub(super) fn run_tab(item: &RestoreItem, run_id: &str) -> OpenTab {
    OpenTab {
        kind: "script-run".into(),
        path: run_id.to_owned(),
        state: serde_json::json!({
            "scriptId": item.script_id,
            "taskId": item.task_id,
            "branchId": item.branch_id,
            "runId": run_id,
            "label": item.script_name,
        }),
        workspace_id: Some(super::WORKSPACE.into()),
        ..OpenTab::default()
    }
}

impl RestoreHost {
    fn checked(&self, id: &str) -> bool {
        !self.excluded.contains(id)
    }

    fn choice_on(&self, row: &Row) -> bool {
        row.choice.as_ref().is_some_and(|choice| {
            choice.required || self.choices.get(&row.id).copied().unwrap_or(choice.default)
        })
    }

    /// What the chosen rows ask the backend to start.
    fn args(&self, state: &State, rows: &[Row]) -> sessionrestore::Args {
        let chosen = |id: &str| {
            rows.iter()
                .any(|r| r.id == id && r.state == RowState::Ready && self.checked(id))
        };
        let containers: Vec<String> = rows
            .iter()
            .filter(|row| row.state == RowState::Ready && self.checked(&row.id))
            .flat_map(|row| {
                if !row.members.is_empty() {
                    row.members.iter().map(|m| m.0.clone()).collect()
                } else if state.docker.items.iter().any(|i| i.id == row.id) {
                    vec![row.id.clone()]
                } else {
                    Vec::new()
                }
            })
            .collect();
        sessionrestore::Args {
            scripts: state
                .scripts
                .iter()
                .filter(|item| chosen(&item.run_id))
                .map(|item| RestoreChoice {
                    run_id: item.run_id.clone(),
                    hash: item.hash.clone(),
                })
                .collect(),
            docker: (!containers.is_empty()).then(|| DockerChoice {
                engine_id: state.docker.engine_id.clone(),
                ids: containers,
            }),
            agents: rows
                .iter()
                .filter(|row| chosen(&row.id))
                .filter(|row| state.agents.iter().any(|a| a.id == row.id))
                .map(|row| AgentChoice {
                    id: row.id.clone(),
                    r#continue: self.choice_on(row),
                })
                .collect(),
        }
    }

    fn selection_bar(&self, ready: &[String], chosen: usize, cx: &mut Context<Self>) -> AnyElement {
        let count = |n: usize| Arg::Count(i64::try_from(n).unwrap_or(i64::MAX));
        let words = t(
            cx,
            workbench::RESTORE_SELECTION_STATUS,
            &[("selected", count(chosen)), ("total", count(ready.len()))],
        );
        let all = cx.listener(|this: &mut Self, (), _, cx| {
            this.excluded.clear();
            cx.notify();
        });
        let ids = ready.to_vec();
        let none = cx.listener(move |this: &mut Self, (), _, cx| {
            this.excluded = ids.iter().cloned().collect();
            cx.notify();
        });
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(lengths::S_2))
            .child(
                div()
                    .text_sm()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(mark("restore-selection", div().child(text(words)))),
            )
            .child(
                div()
                    .flex()
                    .gap(px(lengths::S_1))
                    .child(
                        action_button("restore-select-all")
                            .label(t(cx, common::ACTION_SELECT_ALL_LABEL, &[]))
                            .variant(ButtonVariant::Toolbar)
                            .size(ButtonSize::Kira)
                            .disabled(chosen == ready.len())
                            .on_press(move |w, cx| all(&(), w, cx)),
                    )
                    .child(
                        action_button("restore-select-none")
                            .label(t(cx, common::ACTION_SELECT_NONE_LABEL, &[]))
                            .variant(ButtonVariant::Toolbar)
                            .size(ButtonSize::Kira)
                            .disabled(chosen == 0)
                            .on_press(move |w, cx| none(&(), w, cx)),
                    ),
            )
            .into_any_element()
    }
}

impl RestoreHost {
    /// The checkbox, or the spinner of a row that starts alone, with what the row would start.
    fn row(&self, index: usize, row: &Row, cx: &mut Context<Self>) -> AnyElement {
        let muted = colours::FG_MUTED.hsla();
        let ready = row.state == RowState::Ready;
        let lead = if ready {
            let id = row.id.clone();
            let toggle = cx.listener(move |this: &mut Self, on: &bool, _, cx| {
                if *on {
                    this.excluded.remove(&id);
                } else {
                    this.excluded.insert(id.clone());
                }
                cx.notify();
            });
            form_checkbox("restore-row-toggle", row.label.clone())
                .checked(self.checked(&row.id))
                .on_change(move |on, w, cx| toggle(&on, w, cx))
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(lengths::S_2))
                .child(spinner(13.0, SpinnerIcon::Loading, None))
                .child(text(row.label.clone()))
                .into_any_element()
        };
        let mut head = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_1))
            .child(lead)
            .children(
                row.badges
                    .iter()
                    .map(|words| badge("restore-badge").child(text(words.clone()))),
            );
        let aside = if row.state == RowState::Waiting {
            Some(row.reason.clone())
        } else {
            row.toggle_label.clone()
        };
        if let Some(words) = aside {
            head = head.child(
                div()
                    .ml_auto()
                    .text_sm()
                    .text_color(muted)
                    .child(text(words)),
            );
        }
        let detail = |words: &str| {
            div()
                .truncate()
                .text_sm()
                .text_color(muted)
                .child(text(words.to_owned()))
        };
        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .px(px(lengths::S_3))
            .py(px(lengths::S_2))
            .child(head)
            .when(!row.detail.is_empty(), |d| d.child(detail(&row.detail)))
            .when(!row.folder.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(lengths::S_1))
                        .child(icon("folder").size(12.0))
                        .child(detail(&row.folder)),
                )
            })
            .children(row.members.iter().map(|(id, name, error)| {
                let line = div()
                    .pl(px(lengths::S_3))
                    .text_sm()
                    .text_color(muted)
                    .child(text(name.clone()))
                    .when(!error.is_empty(), |d| d.child(self.failure(error)));
                mark("restore-member", line).data("id", id.clone())
            }))
            .when(!row.error.is_empty(), |d| {
                d.child(mark("restore-row-error", self.failure(&row.error)))
            })
            .when_some(row.choice.clone().filter(|_| ready), |d, choice| {
                let id = row.id.clone();
                let set = cx.listener(move |this: &mut Self, on: &bool, _, cx| {
                    this.choices.insert(id.clone(), *on);
                    cx.notify();
                });
                let checked = self.checked(&row.id);
                d.child(
                    div().pl(px(lengths::S_3)).child(
                        form_checkbox("restore-option-toggle", choice.label)
                            .checked(checked && self.choice_on(row))
                            .disabled(!checked || choice.required)
                            .on_change(move |on, w, cx| set(&on, w, cx)),
                    ),
                )
            });
        // An id per row keeps the two checkboxes' focus apart.
        let body = div().id(("restore-row", index)).child(body);
        mark("restore-row", body)
            .data("id", row.id.clone())
            .data("status", row.status.clone())
            .into_any_element()
    }

    fn failure(&self, words: &str) -> gpui::Div {
        div()
            .text_sm()
            .text_color(colours::ERROR.hsla())
            .child(text(words.to_owned()))
    }

    /// Ready and waiting rows under their group headings.
    fn sections(&self, listed: &[&Row], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut index = 0;
        listed
            .chunk_by(|a, b| a.group == b.group)
            .map(|chunk| {
                let group = chunk[0].group.clone();
                let mut section = div().flex().flex_col().child(
                    div()
                        .text_sm()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(group.clone())),
                );
                for row in chunk {
                    section = section.child(self.row(index, row, cx));
                    index += 1;
                }
                mark("restore-group", section)
                    .data("group", group)
                    .into_any_element()
            })
            .collect()
    }

    fn unavailable(&self, rows: &[&Row], cx: &mut Context<Self>) -> AnyElement {
        let count = i64::try_from(rows.len()).unwrap_or(i64::MAX);
        let title = t(
            cx,
            workbench::RESTORE_UNAVAILABLE_TITLE,
            &[("count", Arg::Count(count))],
        );
        let open = self.show_unavailable;
        let toggle = cx.listener(|this: &mut Self, (), _, cx| {
            this.show_unavailable = !this.show_unavailable;
            cx.notify();
        });
        let muted = colours::FG_MUTED.hsla();
        let list = open.then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .pl(px(lengths::S_5))
                .text_sm()
                .children(rows.iter().map(|row| {
                    let mut line = div()
                        .flex()
                        .flex_col()
                        .child(text(row.label.clone()))
                        .child(div().text_color(muted).child(text(row.reason.clone())));
                    if !row.error.is_empty() {
                        let failure = self.failure(&row.error);
                        line = line.child(mark("restore-row-error", failure));
                    }
                    mark("restore-row", line)
                        .data("id", row.id.clone())
                        .data("status", row.status.clone())
                }))
        });
        let head = action_button("restore-unavailable-toggle")
            .label(title)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .on_press(move |w, cx| toggle(&(), w, cx));
        mark(
            "restore-unavailable",
            div().flex().flex_col().child(head).children(list),
        )
        .into_any_element()
    }
}

impl Render for RestoreHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(state) = self.shown().cloned() else {
            return div().into_any_element();
        };
        let rows = rows::rows(&state, &self.errors, cx);
        let listed: Vec<&Row> = rows
            .iter()
            .filter(|row| row.state != RowState::Unavailable)
            .collect();
        let gone: Vec<&Row> = rows
            .iter()
            .filter(|row| row.state == RowState::Unavailable)
            .collect();
        let ready: Vec<String> = listed
            .iter()
            .filter(|row| row.state == RowState::Ready)
            .map(|row| row.id.clone())
            .collect();
        let chosen = ready.iter().filter(|id| self.checked(id)).count();
        let args = self.args(&state, &rows);

        let dismiss = cx.listener(|this: &mut Self, (), _, cx| this.dismiss(cx));
        let submit = cx.listener(move |this: &mut Self, (), _, cx| this.submit(args.clone(), cx));
        let count = i64::try_from(chosen).unwrap_or(i64::MAX);
        let label = t(
            cx,
            workbench::RESTORE_SUBMIT_LABEL,
            &[("count", Arg::Count(count))],
        );
        let mut view = dialog(
            "restore-dialog",
            t(cx, space::RESTORE_DIALOG_TITLE, &[]),
            t(cx, common::ACTION_CLOSE_LABEL, &[]),
        )
        .close_testid("restore-close")
        .size(DialogSize::Lg)
        .on_close(move |w, cx| dismiss(&(), w, cx))
        .body(div().text_color(colours::FG_MUTED.hsla()).child(text(t(
            cx,
            space::RESTORE_DIALOG_DESCRIPTION,
            &[],
        ))));
        if !ready.is_empty() {
            view = view.body(self.selection_bar(&ready, chosen, cx));
        }
        for section in self.sections(&listed, cx) {
            view = view.body(section);
        }
        if !gone.is_empty() {
            view = view.body(self.unavailable(&gone, cx));
        }
        if !self.call_error.is_empty() {
            let words = alert(AlertVariant::Error).child(text(self.call_error.clone()));
            view = view.body(mark("restore-call-error", words));
        }
        view.footer(
            action_button("restore-submit")
                .label(label)
                .variant(ButtonVariant::DialogPrimary)
                .size(ButtonSize::KiraLg)
                .pending(self.pending)
                .disabled(chosen == 0)
                .on_press(move |w, cx| submit(&(), w, cx)),
        )
        .into_any_element()
    }
}
