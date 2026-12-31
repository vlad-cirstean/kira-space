//! The panel's one toolbar row and its facet menu.

use kira_ui::row;
use kira_ui::scale::Space;
use kira_ui::scale::Width;
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use gpui::{
    AnyElement, AnyWindowHandle, Context, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Pixels, Point, SharedString, Styled as _, Window, div,
};
use kira_core::clock::Clock;
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::oplog::{self, StatusFilter};
use kira_core::persisted::Persisted;
use kira_core::text::t;
use kira_core::view::dialog_host::run_later;
use kira_core::view::overlays;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space, studio, workbench};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
use kira_ui::forms::{
    ToggleItem, ToggleSize, ToggleSpec, ToggleVariant, search_field, single_pick, toggle_button,
};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip_card;
use kira_ui::tokens::lengths;

use super::{AUTOMATION_FACET, OpsPanel, words};

impl OpsPanel {
    /// Modules that have ops, connections that have database ops, then script runs.
    fn facets(&self, cx: &Context<Self>) -> Vec<(String, String)> {
        let Some(log) = &self.log else {
            return Vec::new();
        };
        let mut modules: Vec<&str> = Vec::new();
        let mut connections: Vec<&str> = Vec::new();
        for record in &log.read(cx).records {
            if self.view.hides(record) {
                continue;
            }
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
        let automations = (!self.matching_runs(cx).is_empty()).then(|| {
            let name = t(cx, common::MODULE_AUTOMATIONS_LABEL, &[]);
            (AUTOMATION_FACET.to_owned(), name)
        });
        modules.chain(connections).chain(automations).collect()
    }

    /// A facet toggle keeps the menu open, so it opens again with the new marks.
    pub(super) fn facet_items(
        &self,
        at: Point<Pixels>,
        handle: AnyWindowHandle,
        cx: &mut Context<Self>,
    ) -> Vec<MenuItem> {
        let selected = self.view.facet_values.clone();
        let mut all = Entry::plain("facet-all", t(cx, common::STATE_ALL_OPTION, &[]));
        all.test_id = Some("ops-facet-all".into());
        let view = cx.weak_entity();
        let mut items = vec![
            MenuItem::on_view(all, view, handle, |this: &mut Self, _, cx| {
                this.edit(cx, |view| view.facet_values.clear());
            }),
            MenuItem::Separator,
        ];
        for (value, label) in self.facets(cx) {
            let mut entry = Entry::plain(format!("facet-{value}"), label);
            entry.test_id = Some(format!("ops-facet-{value}").into());
            let checked = selected.contains(&value);
            let view = cx.weak_entity();
            items.push(MenuItem::Checkbox {
                entry,
                checked,
                keep_open: true,
                run: Rc::new(move |cx| {
                    let value = value.clone();
                    run_later(view.clone(), handle, cx, move |this, window, cx| {
                        this.edit(cx, |view| {
                            match view.facet_values.iter().position(|v| *v == value) {
                                Some(found) => {
                                    view.facet_values.remove(found);
                                }
                                None => view.facet_values.push(value),
                            }
                        });
                        let items = this.facet_items(at, handle, cx);
                        overlays::open_menu(window, at, items, cx);
                    });
                }),
            });
        }
        items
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
            .find(|(_, value, _)| *value == status)
            .map_or("", |(key, _, _)| *key);
        let counts = tabs
            .iter()
            .map(|(_, value, _)| {
                (*value == StatusFilter::Running && running > 0).then(|| running.to_string().into())
            })
            .collect();
        let pick = cx.weak_entity();
        single_pick("ops-tab", items, selected, move |value, _, cx| {
            let Some(&(_, value, _)) = tabs.iter().find(|(key, _, _)| value == *key) else {
                return;
            };
            pick.update(cx, |this, cx| {
                this.edit(cx, |view| view.status_filter = value);
            })
            .ok();
        })
        .counts("ops-tab-count", counts)
        .variant(ToggleVariant::Outline)
        .size(ToggleSize::Kira)
        .into_any_element()
    }

    pub(super) fn toolbar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(log) = &self.log else {
            return div().into_any_element();
        };
        let running = self.running_count(cx);
        let (status, selected, background, shown) = (
            self.view.status_filter,
            self.view.facet_values.len(),
            self.view.background_count(&log.read(cx).records),
            self.view.show_background,
        );
        let count = i64::try_from(background).unwrap_or(i64::MAX);
        let background = if count > 0 {
            let count = [("count", Arg::Count(count))];
            t(cx, space::OPERATIONS_BACKGROUND_COUNT_LABEL, &count)
        } else {
            t(cx, space::OPERATIONS_BACKGROUND_LABEL, &[])
        };
        let show = cx.listener(move |this: &mut Self, (), _, cx| {
            let show = !this.view.show_background;
            this.edit(cx, |view| view.show_background = show);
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
        let open = cx.listener(|this: &mut Self, at: &Point<Pixels>, window, cx| {
            this.open_menu(None, *at, window, cx);
        });
        let facet = action_button("ops-facet")
            .content(
                row(Space::S1).child(text(facet_label)).children(
                    (selected > 0)
                        .then(|| mark("ops-facet-count", div().child(text(selected.to_string())))),
                ),
            )
            .icon("filter")
            .icon_size(lengths::T_MD)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Status)
            .focus_handle(&self.facet_focus)
            .bounds_into(self.facet_bounds.clone())
            .on_press_at(move |drawn, w, cx| open(&drawn.bottom_left(), w, cx));
        let clear = cx.listener(|this: &mut Self, (), _, cx| {
            let now = Clock::now(cx).as_millisecond();
            let Some(log) = this.log.clone() else { return };
            this.view.clear(&log.read(cx).records, now);
            this.logged(cx);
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
                        .tooltip(tooltip_card(t(cx, space::OPERATIONS_CLEAR_HINT_HINT, &[])))
                        .on_press(move |w, cx| clear(&(), w, cx)),
                ),
            )
            .id("ops-toolbar")
            .into_any_element()
    }
}
