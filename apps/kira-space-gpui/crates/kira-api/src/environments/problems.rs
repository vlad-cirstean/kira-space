//! A bar per config file that does not parse or validate: rows follow its last valid text.

use gpui::{
    Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window,
    div, px,
};
use kira_core::slices::SliceWindow;
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, workbench};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_studio::environments::environment_name;
use kira_ui::controls::{AlertVariant, ButtonSize, ButtonVariant, action_button, alert};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::bridge::{self, ApiConfigFile, ApiConfigView};

use super::data::follow;
use super::dialog::DialogHost;
use super::dialog_host;

pub(crate) struct ConfigProblems {
    config: Option<Query<ApiConfigView>>,
    dialogs: Entity<DialogHost>,
    _subscriptions: Vec<Subscription>,
}

fn named(file: &ApiConfigFile) -> String {
    if file.name.is_empty() {
        environment_name(&file.file)
    } else {
        file.name.clone()
    }
}

impl ConfigProblems {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let config = Key::new(bridge::API_CONFIG_SERVICE_VIEW, &[(); 0])
            .ok()
            .map(|key| Query::new(&key, Keep::WhileOpen, cx));
        let mut subscriptions: Vec<Subscription> = follow(cx).into();
        subscriptions.extend(config.as_ref().map(|q| q.observe(cx)));
        Self {
            config,
            dialogs: dialog_host(win, window, cx),
            _subscriptions: subscriptions,
        }
    }

    fn edit(&self, id: &'static str, label: String, file: &str) -> gpui::AnyElement {
        let (dialogs, file) = (self.dialogs.clone(), file.to_owned());
        action_button(id)
            .label(label)
            .variant(ButtonVariant::Dialog)
            .size(ButtonSize::KiraLg)
            .on_press(move |window, cx| {
                let file = file.clone();
                dialogs.update(cx, |host, cx| {
                    host.open(file, "yaml".to_owned(), window, cx);
                });
            })
            .into_any_element()
    }
}

impl Render for ConfigProblems {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let files: Vec<ApiConfigFile> = self
            .config
            .as_ref()
            .and_then(|q| q.state(cx).data)
            .map(|v| v.files.clone())
            .unwrap_or_default();
        let broken: Vec<_> = files.iter().filter(|f| f.problem.is_some()).collect();
        let partial: Vec<_> = files
            .iter()
            .filter(|f| f.problem.is_none() && !f.skipped.is_empty())
            .collect();
        if broken.is_empty() && partial.is_empty() {
            return div().into_any_element();
        }
        let edit_label = t(cx, common::ACTION_EDIT_LABEL, &[]);
        let mut section = div()
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(lengths::S_2))
            .p(px(lengths::S_2));
        for file in broken {
            let mut block = div().flex().flex_col().gap(px(lengths::S_1)).child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(lengths::S_2))
                    .min_w_0()
                    .child(mark("api-config-problem-name", text(named(file))))
                    .child(mark(
                        "config-file-problem",
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(alert(AlertVariant::Error).child(text(t(
                                cx,
                                common::CONFIG_FORM_UNREADABLE_STATUS,
                                &[],
                            )))),
                    ))
                    .child(self.edit("api-config-problem-edit", edit_label.clone(), &file.file)),
            );
            if file.last_good {
                block = block.child(mark(
                    "api-config-last-good",
                    div().text_color(colours::FG_SUBTLE.hsla()).child(text(t(
                        cx,
                        workbench::ENVIRONMENTS_CONFIG_LAST_GOOD_HINT,
                        &[],
                    ))),
                ));
            }
            section = section.child(block);
        }
        for file in partial {
            let title = t(
                cx,
                workbench::ENVIRONMENTS_CONFIG_SKIPPED_TITLE,
                &[
                    ("count", file.skipped.len().into()),
                    ("name", named(file).into()),
                ],
            );
            let mut list = div()
                .flex()
                .flex_col()
                .gap(px(lengths::S_1))
                .child(text(title));
            list = list.child(text(t(
                cx,
                workbench::ENVIRONMENTS_CONFIG_SKIPPED_HINT,
                &[],
            )));
            for item in &file.skipped {
                let label = if !item.name.is_empty() {
                    item.name.clone()
                } else if !item.id.is_empty() {
                    item.id.clone()
                } else {
                    format!("#{}", item.index + 1)
                };
                let line = t(
                    cx,
                    workbench::ENVIRONMENTS_CONFIG_SKIPPED_LABEL,
                    &[
                        ("line", item.line.to_string().into()),
                        ("label", label.into()),
                        ("message", item.message.clone().into()),
                    ],
                );
                list = list.child(mark("api-config-skipped-item", text(line)));
            }
            section = section.child(mark(
                "api-config-skipped",
                alert(AlertVariant::Warn).child(list).child(self.edit(
                    "api-config-skipped-edit",
                    edit_label.clone(),
                    &file.file,
                )),
            ));
        }
        mark("api-config-problems", section).into_any_element()
    }
}
