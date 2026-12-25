//! The uncommitted files under the committed ones, the one cursor over both lists, and the step to
//! the next file still to be read.

use std::collections::HashMap;

use gpui::{
    AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use kira_core::announce::announce;
use kira_core::text::t;
use kira_core::work::review_pane::{FileOrigin, WorkingSection};
use kira_git_state::view_state::FileListMode;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_review::changed::{ChangedFiles, FilesEvent, ReviewToggled};
use kira_review::model::Attention;
use kira_ui::controls::disclosure;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};

use crate::review::ReviewView;
use crate::review_files_pane::attention;

pub(crate) struct Working {
    pub(crate) section: Option<WorkingSection>,
    tree: Entity<ChangedFiles>,
    open: bool,
    cursor: Option<(FileOrigin, String)>,
    _subscriptions: [Subscription; 2],
}

impl Working {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<ReviewView>) -> Self {
        let tree = cx.new(|cx| ChangedFiles::new(FileListMode::Tree, window, cx));
        let subscriptions = [
            cx.subscribe(&tree, |this, tree, event: &FilesEvent, cx| {
                let Some((path, pinned)) = tree.read(cx).opened(event) else {
                    return;
                };
                this.set_cursor(FileOrigin::Working, path.clone(), cx);
                this.open_working(&path, pinned, cx);
            }),
            cx.subscribe(&tree, |this, _, toggled: &ReviewToggled, cx| {
                let Some(section) = &this.working.section else {
                    return;
                };
                let on_toggle = section.on_toggle.clone();
                on_toggle(toggled.paths.clone(), toggled.reviewed, cx);
            }),
        ];
        Self {
            section: None,
            tree,
            open: true,
            cursor: None,
            _subscriptions: subscriptions,
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.section.as_ref().map_or(0, |s| s.files.len())
    }

    fn states(&self) -> HashMap<String, Attention> {
        let Some(section) = &self.section else {
            return HashMap::new();
        };
        section
            .files
            .iter()
            .map(|f| {
                let state = section.reviews.get(&f.path);
                (f.path.clone(), state.map(attention).unwrap_or_default())
            })
            .collect()
    }
}

impl ReviewView {
    pub(crate) fn set_working(&mut self, section: Option<WorkingSection>, cx: &mut Context<Self>) {
        self.working.section = section;
        self.sync_working_tree(cx);
        cx.notify();
    }

    pub(crate) fn sync_working_tree(&mut self, cx: &mut Context<Self>) {
        let files = self
            .working
            .section
            .as_ref()
            .map_or_else(Vec::new, |s| s.files.clone());
        let states = self.working.states();
        let (filter, mode) = (self.filter.read(cx).value().to_string(), self.list_mode);
        self.working.tree.update(cx, |tree, cx| {
            tree.embed(&filter, mode, cx);
            tree.set_files(&files, cx);
            tree.set_reviewed(states, cx);
        });
    }

    fn open_working(&mut self, path: &str, pinned: bool, cx: &mut Context<Self>) {
        if let Some(on_open) = self.working.section.as_ref().map(|s| s.on_open.clone()) {
            on_open(path, pinned, cx);
        }
    }

    pub(crate) fn has_working(&self, path: &str) -> bool {
        let files = self.working.section.iter().flat_map(|s| &s.files);
        files.into_iter().any(|f| f.path == path)
    }

    /// One row is selected across both lists; a cursor in the uncommitted one opens its section.
    pub(crate) fn set_cursor(&mut self, origin: FileOrigin, path: String, cx: &mut Context<Self>) {
        let cursor = Some((origin, path));
        if self.working.cursor == cursor {
            return;
        }
        let (mine, other) = match origin {
            FileOrigin::Committed => (&self.files_pane.tree, &self.working.tree),
            FileOrigin::Working => (&self.working.tree, &self.files_pane.tree),
        };
        let (mine, other) = (mine.clone(), other.clone());
        if let Some((_, path)) = &cursor {
            mine.update(cx, |tree, cx| tree.select(path, cx));
        }
        other.update(cx, ChangedFiles::clear_selection);
        self.working.open |= origin == FileOrigin::Working;
        self.working.cursor = cursor;
        cx.notify();
    }

    /// Committed files in the order shown, then uncommitted ones.
    fn slots(&self, cx: &gpui::App) -> Vec<(FileOrigin, String, Attention)> {
        let committed: HashMap<&str, Attention> = self
            .files
            .read(cx)
            .files()
            .iter()
            .map(|e| (e.change.path.as_str(), attention(&e.review)))
            .collect();
        let working = self.working.states();
        let mut slots = Vec::new();
        for path in self.files_pane.tree.read(cx).ordered_paths() {
            let state = committed.get(path.as_str()).copied().unwrap_or_default();
            slots.push((FileOrigin::Committed, path, state));
        }
        for path in self.working.tree.read(cx).ordered_paths() {
            let state = working.get(&path).copied().unwrap_or_default();
            slots.push((FileOrigin::Working, path, state));
        }
        slots
    }

    pub(crate) fn can_step(&self, cx: &gpui::App) -> bool {
        self.slots(cx)
            .iter()
            .any(|(.., state)| *state != Attention::Reviewed)
    }

    /// Selects the next or previous file still to be read, wrapping.
    pub(crate) fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let slots = self.slots(cx);
        let count = slots.len();
        let at = self
            .working
            .cursor
            .as_ref()
            .and_then(|(origin, path)| slots.iter().position(|(o, p, _)| o == origin && p == path))
            .unwrap_or(if forward { count.saturating_sub(1) } else { 0 });
        let next = (1..=count)
            .map(|n| {
                let n = if forward { n } else { count * 2 - n };
                (at + n) % count
            })
            .find(|&i| slots[i].2 != Attention::Reviewed);
        let Some((origin, path, _)) = next.map(|i| slots[i].clone()) else {
            announce(t(cx, git::REVIEW_ALL_REVIEWED_ANNOUNCE, &[]), cx);
            return;
        };
        self.set_cursor(origin, path.clone(), cx);
        match origin {
            FileOrigin::Committed => self
                .files
                .update(cx, |files, cx| files.select(&path, false, cx)),
            FileOrigin::Working => self.open_working(&path, false, cx),
        }
    }

    /// `fill`: the section is the only list and takes the pane, else it is as tall as its rows.
    pub(crate) fn working_section(
        &mut self,
        fill: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.working.count() == 0 {
            return None;
        }
        self.sync_working_tree(cx);
        let states = self.working.states();
        let count = |wanted| states.values().filter(|a| **a == wanted).count() as i64;
        let changed = count(Attention::Changed);
        let mut counts = div()
            .flex()
            .gap(px(lengths::S_2))
            .text_color(colours::FG_MUTED.hsla());
        if changed > 0 {
            counts = counts.child(mark(
                "review-working-changed-count",
                div().text_color(colours::WARN.hsla()).child(text(t(
                    cx,
                    git::REVIEW_CHANGED_COUNT_LABEL,
                    &[("count", Arg::Count(changed))],
                ))),
            ));
        }
        counts = counts.child(div().flex_1()).child(text(t(
            cx,
            git::REVIEW_REVIEWED_COUNT_LABEL,
            &[
                ("reviewed", Arg::Count(count(Attention::Reviewed))),
                ("total", Arg::Count(states.len() as i64)),
            ],
        )));
        let rows = self.working.tree.read(cx).row_count();
        let this = cx.weak_entity();
        let section = disclosure("review-working-header")
            .label(t(cx, common::CHANGES_UNCOMMITTED_LABEL, &[]))
            .glyph("edit", colours::WARN.hsla())
            .open(self.working.open)
            .fill(fill)
            .shrink(!fill)
            .aside(counts)
            .on_toggle(move |open, _, cx| {
                this.update(cx, |this, cx| {
                    this.working.open = open;
                    cx.notify();
                })
                .ok();
            })
            .child(
                div()
                    .px(px(lengths::S_2))
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, git::REVIEW_WORKING_HINT, &[]))),
            )
            .child(mark(
                "review-working-tree",
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .when(fill, |el| el.flex_1())
                    .when(!fill, |el| el.h(px(lengths::ROW_HEIGHT * rows as f32)))
                    .child(self.working.tree.clone()),
            ));
        Some(
            mark(
                "review-working",
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .when(fill, |el| el.flex_1())
                    .child(section),
            )
            .into_any_element(),
        )
    }
}
