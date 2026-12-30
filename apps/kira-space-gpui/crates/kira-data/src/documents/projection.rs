//! The fields popover: the top-level fields the read returns, applied when it closes.

use kira_core::view::choice::view_checkbox;
use kira_ui::Space;
use kira_ui::style::KiraStyle as _;
use std::collections::HashSet;

use gpui::prelude::*;
use gpui::{AnyElement, Context, Pixels, Point, Window, div};
use kira_i18n::messages::catalog::{common, studio};
use kira_studio::{Connections, document};
use kira_ui::controls::{ButtonVariant, action_button};
use kira_ui::overlay::{Draft as Dismissal, point_popover};
use kira_ui::{mark, text};
use serde_json::json;

use crate::documents::DocumentView;
use crate::pager::Paged as _;
use crate::view::say;

pub(super) struct Draft {
    at: Point<Pixels>,
    /// The page's fields, and the projected ones the page lacks.
    names: Vec<String>,
    initial: Vec<String>,
    selected: HashSet<String>,
    all_chosen: bool,
}

impl DocumentView {
    pub(super) fn open_fields(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let docs = self.shown.iter().flat_map(|s| s.docs.iter());
        let mut names = document::field_names(docs.map(|d| d.body.as_str()));
        let initial = self.projection.clone().unwrap_or_else(|| names.clone());
        for name in &initial {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        self.fields = Some(Draft {
            at,
            names,
            selected: initial.iter().cloned().collect(),
            initial,
            all_chosen: false,
        });
        cx.notify();
    }

    fn close_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(draft) = self.fields.take() else {
            return;
        };
        cx.notify();
        let selected: Vec<String> = draft
            .names
            .iter()
            .filter(|n| draft.selected.contains(*n))
            .cloned()
            .collect();
        let next = document::projection_on_close(
            &selected,
            &draft.initial,
            draft.names.len(),
            draft.all_chosen,
        );
        if let Some(projection) = next
            && projection != self.projection
        {
            self.projection = projection;
            self.save(&json!({ "projection": self.projection }), cx);
            self.restart(window, cx);
        }
    }

    pub(super) fn fields_menu(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let draft = self.fields.as_ref()?;
        let view = cx.entity();
        let (close, all, none) = (view.clone(), view.clone(), view.clone());
        let mut popover = point_popover("document-projection-menu", draft.at)
            .draft(Dismissal::Commits)
            .toggle(self.fields_button.clone())
            .on_close(move |window, cx| {
                close.update(cx, |view, cx| view.close_fields(window, cx));
            });
        let choose = |id: &'static str,
                      icon: &'static str,
                      label: gpui::SharedString,
                      view: gpui::Entity<Self>,
                      every: bool| {
            action_button(id)
                .icon(icon)
                .label(label)
                .variant(ButtonVariant::Toolbar)
                .on_press(move |_, cx| {
                    view.update(cx, |view, cx| {
                        if let Some(draft) = &mut view.fields {
                            draft.selected = if every {
                                draft.names.iter().cloned().collect()
                            } else {
                                HashSet::new()
                            };
                            draft.all_chosen = every;
                            cx.notify();
                        }
                    });
                })
        };
        popover = popover.child(
            div()
                .flex()
                .gap_by(Space::S2)
                .child(choose(
                    "document-projection-select-all",
                    "check-all",
                    say(common::STATE_ALL_OPTION, cx),
                    all,
                    true,
                ))
                .child(choose(
                    "document-projection-select-none",
                    "clear-all",
                    say(common::STATE_NONE_OPTION, cx),
                    none,
                    false,
                )),
        );
        if draft.names.is_empty() {
            let empty = say(studio::DOCUMENTS_PROJECTION_EMPTY, cx);
            popover = popover.child(text(empty));
        }
        for name in &draft.names {
            let owned = name.clone();
            let checkbox = view_checkbox(
                "document-projection-menu-item",
                name.clone(),
                draft.selected.contains(name),
                cx,
                move |view: &mut Self, checked, _, cx| {
                    if let Some(draft) = &mut view.fields {
                        if checked {
                            draft.selected.insert(owned.clone());
                        } else {
                            draft.selected.remove(&owned);
                        }
                        draft.all_chosen = false;
                        cx.notify();
                    }
                },
            );
            popover = popover.child(checkbox);
        }
        let connections = Connections::shared(cx);
        let server = connections
            .read(cx)
            .has_cap(&self.connection_id, "projection");
        let hint = if server {
            studio::DOCUMENTS_PROJECTION_FOOTER_SERVER_HINT
        } else {
            studio::DOCUMENTS_PROJECTION_FOOTER_CLIENT_HINT
        };
        popover = popover.child(mark(
            "document-projection-menu-footer",
            div().child(text(say(hint, cx))),
        ));
        Some(popover.into_any_element())
    }
}
