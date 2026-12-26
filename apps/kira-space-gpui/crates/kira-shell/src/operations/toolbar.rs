//! The panel's one toolbar row and its facet menu.

use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement as _, ParentElement as _,
    SharedString, Styled as _, Window, div,
};
use kira_core::clock::Clock;
use kira_core::oplog::{self, StatusFilter};
use kira_core::persisted::Persisted;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space, studio, workbench};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, measured};
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleSpec, ToggleVariant, search_field, toggle_button, toggle_group,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::menu::{MenuEntry, Row as MenuRow};
use kira_ui::tokens::lengths;

use super::{OpsPanel, words};

impl OpsPanel {
    /// Modules that have ops, then connections that have database ops.
    fn facets(&self, cx: &Context<Self>) -> Vec<(String, String)> {
        let Some(log) = &self.log else {
            return Vec::new();
        };
        let mut modules: Vec<&str> = Vec::new();
        let mut connections: Vec<&str> = Vec::new();
        for record in &log.read(cx).records {
            if record.module == "database" {
                let id = record.connection_id.as_deref().unwrap_or_default();
                if !connections.contains(&id) {
                    connections.push(id);
                }
            } else if !modules.contains(&record.module.as_str()) {
                modules.push(&record.module);
            }
        }
        let held = self.connections.read(cx);
        let modules = modules
            .into_iter()
            .map(|id| (id.to_owned(), words::module_name(id, cx)));
        let connections = connections.into_iter().map(|id| {
            let name = if id.is_empty() {
                t(cx, studio::OPERATIONS_NO_CONNECTION_LABEL, &[])
            } else {
                words::connection_name(id, held).unwrap_or_else(|| "—".to_owned())
            };
            (format!("{}{id}", oplog::DB_FACET_PREFIX), name)
        });
        modules.chain(connections).collect()
    }

    pub(super) fn facet_entries(&self, cx: &mut Context<Self>) -> Vec<MenuEntry> {
        let selected = self
            .log
            .as_ref()
            .map(|log| log.read(cx).facet_values.clone())
            .unwrap_or_default();
        let mut row = MenuRow::new("facet-all", t(cx, common::STATE_ALL_OPTION, &[]));
        row.test_id = Some("ops-facet-all".into());
        let all = cx.listener(|this: &mut Self, (), _, cx| {
            this.edit(cx, |log| log.facet_values.clear());
        });
        let mut entries = vec![
            MenuEntry::item(row, move |w, cx| all(&(), w, cx)),
            MenuEntry::Separator,
        ];
        for (value, label) in self.facets(cx) {
            let mut row = MenuRow::new(format!("facet-{value}"), label);
            row.test_id = Some(format!("ops-facet-{value}").into());
            let checked = selected.contains(&value);
            let toggle = cx.listener(move |this: &mut Self, (), _, cx| {
                let value = value.clone();
                this.edit(cx, |log| {
                    if let Some(at) = log.facet_values.iter().position(|v| *v == value) {
                        log.facet_values.remove(at);
                    } else {
                        log.facet_values.push(value);
                    }
                });
            });
            let mut entry = MenuEntry::checkbox(row, checked, move |w, cx| toggle(&(), w, cx));
            if let MenuEntry::Checkbox { keep_open, .. } = &mut entry {
                *keep_open = true;
            }
            entries.push(entry);
        }
        entries
    }

    fn tabs_bar(&self, status: StatusFilter, running: usize, cx: &mut Context<Self>) -> AnyElement {
        let tabs = [
            ("all", StatusFilter::All, common::STATE_ALL_OPTION),
            (
                "running",
                StatusFilter::Running,
                common::STATE_RUNNING_STATUS,
            ),
            (
                "error",
                StatusFilter::Error,
                workbench::OP_LOG_ERRORS_OPTION,
            ),
        ];
        let items = tabs
            .iter()
            .map(|(key, _, label)| ToggleItem {
                value: SharedString::new_static(key),
                label: t(cx, *label, &[]).into(),
                icon: None,
            })
            .collect();
        let selected = tabs
            .iter()
            .filter(|(_, value, _)| *value == status)
            .map(|(key, _, _)| SharedString::new_static(key))
            .collect();
        let counts = tabs
            .iter()
            .map(|(_, value, _)| {
                (*value == StatusFilter::Running && running > 0).then(|| running.to_string().into())
            })
            .collect();
        let pick = cx.weak_entity();
        toggle_group("ops-tab", items, selected)
            .counts("ops-tab-count", counts)
            .variant(ToggleVariant::Outline)
            .size(ToggleSize::Kira)
            .on_change(move |values, _, cx| {
                // A press on the chosen tab leaves it.
                let Some(&(_, value, _)) = tabs
                    .iter()
                    .find(|(key, _, _)| values.first().is_some_and(|v| v == key))
                else {
                    return;
                };
                pick.update(cx, |this, cx| {
                    this.edit(cx, |log| log.status_filter = value);
                })
                .ok();
            })
            .into_any_element()
    }

    pub(super) fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(log) = &self.log else {
            return div().into_any_element();
        };
        let running = self.running_count(cx);
        let (status, selected, background, shown) = {
            let log = log.read(cx);
            (
                log.status_filter,
                log.facet_values.len(),
                log.background_count(),
                log.show_background,
            )
        };
        let count = i64::try_from(background).unwrap_or(i64::MAX);
        let background = if count > 0 {
            let count = [("count", Arg::Count(count))];
            t(cx, space::OPERATIONS_BACKGROUND_COUNT_LABEL, &count)
        } else {
            t(cx, space::OPERATIONS_BACKGROUND_LABEL, &[])
        };
        let show = cx.listener(move |this: &mut Self, (), _, cx| {
            let Some(log) = &this.log else { return };
            let show = !log.read(cx).show_background;
            this.edit(cx, |log| log.show_background = show);
            if let Err(error) = Persisted::write(oplog::SHOW_BACKGROUND_KEY, &show, cx) {
                kira_core::log::warn("oplog", "cannot save the background toggle", Some(&error));
            }
        });
        let background = ToggleSpec {
            testid: "ops-background".into(),
            label: background.into(),
            glyph: None,
            pressed: shown,
            variant: ToggleVariant::Default,
            size: ToggleSize::Kira,
            on_press: Some(Rc::new(move |w, cx| show(&(), w, cx))),
        };
        let mut facet_label = t(cx, space::OPERATIONS_MODULE_LABEL, &[]);
        if selected > 0 {
            facet_label.push(' ');
        }
        let under = self.facet_bounds.clone();
        let open = cx.listener(|this: &mut Self, (), _, cx| {
            this.open_menu(None, this.facet_bounds.get().bottom_left(), cx);
        });
        let facet =
            measured(
                under,
                action_button("ops-facet")
                    .content(row(Space::S1).child(text(facet_label)).children(
                        (selected > 0).then(|| {
                            mark("ops-facet-count", div().child(text(selected.to_string())))
                        }),
                    ))
                    .icon("filter")
                    .icon_size(lengths::T_MD)
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Status)
                    .focus_handle(&self.facet_focus)
                    .on_press(move |w, cx| open(&(), w, cx)),
            );
        let clear = cx.listener(|this: &mut Self, (), _, cx| {
            let now = Clock::now(cx).as_millisecond();
            this.edit(cx, |log| log.clear(now));
        });
        let filter = search_field(
            "ops-filter",
            &self.filter,
            t(cx, workbench::OP_LOG_FILTER_ARIA, &[]),
            t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
        );
        row(Space::S4)
            .flex_none()
            .pad_x(Space::S4)
            .pad_y(Space::S2)
            .child(div().wide(Width::W40).flex_none().child(filter))
            .child(self.tabs_bar(status, running, cx))
            .child(facet)
            .child(toggle_button(background, window, cx))
            .child(
                div().ml_auto().child(
                    action_button("ops-clear")
                        .label(t(cx, common::ACTION_CLEAR_LABEL, &[]))
                        .icon("clear-all")
                        .variant(ButtonVariant::Toolbar)
                        .size(ButtonSize::Kira)
                        .on_press(move |w, cx| clear(&(), w, cx)),
                ),
            )
            .id("ops-toolbar")
            .into_any_element()
    }
}
