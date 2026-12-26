//! The archived-task finder beside the history toggle.

use std::rc::Rc;

use gpui::{Context, IntoElement, ParentElement as _, Pixels, Point, Styled as _, div, point};
use kira_ade_state::board::calendar::iso_to_offset;
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_i18n::format::date_time;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, action_button};
use kira_ui::overlay::popover::point_popover;
use kira_ui::picker::{PickerOption, combobox};
use kira_ui::scale::{Height, Width};
use kira_wire::adewire::HistoryEntry;

use super::PlanView;
use super::add::combobox_labels;
use super::model::repo_label;

/// The open finder. Its options are fixed when it opens, so the list is ranked once.
pub(super) struct Finder {
    at: Point<Pixels>,
    options: Rc<Vec<PickerOption>>,
}

impl PlanView {
    fn archived(&self, cx: &Context<Self>) -> Vec<HistoryEntry> {
        self.queries
            .as_ref()
            .and_then(|q| q.history.state(cx).data)
            .map(|r| r.history.clone())
            .unwrap_or_default()
    }

    fn open_finder(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let repos = self.repos(cx);
        let options = self
            .archived(cx)
            .into_iter()
            .map(|entry| {
                let labels: Vec<String> = entry
                    .code_repo_ids
                    .iter()
                    .map(|id| repo_label(&repos, id))
                    .collect();
                let mut facts = Vec::new();
                if entry.jira_key != entry.title {
                    facts.push(entry.jira_key.clone());
                }
                facts.push(labels.join(" · "));
                let at = date_time(Clock::locale(cx), entry.archived_at, &Clock::zone(cx));
                facts.push(at.unwrap_or_default());
                if entry.merged_at.is_some() {
                    facts.push(t(cx, common::MERGED_STATUS, &[]));
                }
                facts.retain(|fact| !fact.is_empty());
                let mut option = PickerOption::new(entry.task_id, entry.title);
                option.subtitle = Some(facts.join(" · ").into());
                if !entry.jira_key.is_empty() {
                    option.keywords = vec![entry.jira_key.into()];
                }
                option
            })
            .collect();
        self.finder = Some(Finder {
            at,
            options: Rc::new(options),
        });
        cx.notify();
    }

    /// Opens history on the day the task left the Plan.
    fn reveal_archived(&mut self, task_id: &str, cx: &mut Context<Self>) {
        self.show_history = true;
        let day = self
            .archived(cx)
            .into_iter()
            .find(|entry| entry.task_id == task_id)
            .map(|entry| entry.archived_at)
            .zip(self.model(cx))
            .map(|(at, model)| iso_to_offset(&model.today, &Clock::iso_date(at, cx)));
        if let Some(day) = day {
            self.reveal_day(day, cx);
        }
    }

    fn close_finder(&mut self, cx: &mut Context<Self>) {
        if self.finder.take().is_some() {
            cx.notify();
        }
    }

    /// The finder's button, absent while nothing is archived, with its open list.
    pub(super) fn finder_control(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if self.archived(cx).is_empty() {
            return None;
        }
        let label = t(cx, space::ADE_PLAN_HISTORY_FIND_LABEL, &[]);
        let view = cx.entity();
        let button = action_button("ade-archived-find")
            .icon("search")
            .label(label.clone())
            .size(ButtonSize::KiraIcon)
            .on_press(move |window, cx| {
                // Below the button and level with its left edge, as the web's popover.
                let half = Height::Control.px() / 2.;
                let at = window.mouse_position() + point(-half, half);
                view.update(cx, |this, cx| this.open_finder(at, cx));
            });
        let list = self.finder.as_ref().map(|finder| {
            let view = cx.entity();
            let (close, dismiss) = (view.clone(), view.clone());
            let picker = combobox(
                "ade-archived-find",
                finder.options.clone(),
                combobox_labels(cx),
            )
            .placeholder(label)
            .empty(t(cx, common::STATE_NO_MATCHES_EMPTY, &[]))
            .first_active()
            .on_select(move |task_id, _, cx| {
                view.update(cx, |this, cx| {
                    this.selected = Some(task_id.to_string());
                    this.reveal_archived(task_id.as_ref(), cx);
                    this.close_finder(cx);
                });
            })
            .on_close(move |_, cx| close.update(cx, |this, cx| this.close_finder(cx)));
            point_popover("ade-archived-finder", finder.at)
                .width(f32::from(Width::W96.px()))
                .flush(true)
                .on_close(move |_, cx| dismiss.update(cx, |this, cx| this.close_finder(cx)))
                .child(picker)
        });
        Some(div().flex().child(button).children(list))
    }
}
