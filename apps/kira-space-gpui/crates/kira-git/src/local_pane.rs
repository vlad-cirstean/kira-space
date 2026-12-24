//! What is not a commit: the uncommitted-changes strip over the graph, and the detail pane of the
//! working tree or of a stash.

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, Render, Role, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::clock::Clock;
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::view::overlays;
use kira_git_state::host::CommitFile;
use kira_git_state::session::GitSession;
use kira_git_state::store::DecorationRef;
use kira_git_state::view_state::FileListMode;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_i18n::{Arg, format};
use kira_ui::controls::{AlertVariant, alert, badge, empty_state, focus_for, pressable};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::tooltip::tooltip;
use kira_ui::tokens::{colours, lengths};
use kira_wire::porcelain::{FileChange, StashEntry};

use crate::detail_pane::opened;
use crate::list::{lane_colors, row_metrics};
use crate::pane::{FilePane, PaneEvent, PaneFiles, copy_path_item, pane_head};
use crate::view::RepoGraphView;

/// The head row is nearly always on the first page; unloaded, the strip draws no node.
const HEAD_SCAN_LIMIT: u32 = 200;

/// The pane of the working tree while its strip is selected, else of the selected stash.
pub(crate) struct LocalPane {
    pane: PaneFiles,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<PaneEvent> for LocalPane {}

impl LocalPane {
    pub(crate) fn new(
        session: Entity<GitSession>,
        tabs: Entity<TabsStore>,
        code_repo_id: &str,
        mode: FileListMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pane = PaneFiles::new(session, tabs, code_repo_id, mode, window, cx);
        let (working, stashes) = {
            let session = pane.session.read(cx);
            (session.working.clone(), session.stashes.clone())
        };
        let subscriptions = [
            cx.observe_in(&working, window, |this: &mut Self, _, window, cx| {
                this.sync(window, cx)
            }),
            cx.observe_in(&stashes, window, |this: &mut Self, _, window, cx| {
                this.sync(window, cx)
            }),
            cx.subscribe_in(&pane.tree, window, Self::on_files),
        ];
        let mut this = Self {
            pane,
            _subscriptions: subscriptions,
        };
        this.sync(window, cx);
        this
    }

    fn listed(&self, cx: &App) -> (Option<String>, Vec<FileChange>) {
        let session = self.pane.session.read(cx);
        let working = session.working.read(cx);
        if working.selected() {
            return (Some("working".to_owned()), working.files().to_vec());
        }
        let stashes = session.stashes.read(cx);
        let sha = stashes.selected().map(|entry| entry.sha.clone());
        (sha, stashes.changes().unwrap_or_default().to_vec())
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (shown, files) = self.listed(cx);
        if self.pane.shown != shown {
            self.pane.shown = shown;
            self.pane.tree.update(cx, |tree, cx| tree.reset(window, cx));
        }
        self.pane
            .tree
            .update(cx, |tree, cx| tree.set_files(&files, cx));
        cx.notify();
    }

    fn stash(&self, cx: &App) -> Option<StashEntry> {
        let session = self.pane.session.read(cx);
        if session.working.read(cx).selected() {
            return None;
        }
        session.stashes.read(cx).selected().cloned()
    }

    fn head(&self, cx: &Context<Self>) -> AnyElement {
        let bar = pane_head();
        let Some(stash) = self.stash(cx) else {
            let title = t(cx, git::DETAIL_WORKING_TITLE, &[]);
            return mark("detail-head", bar.child(text(title))).into_any_element();
        };
        let base: String = stash.base_sha.chars().take(7).collect();
        let age = format::age_compact(
            &self.pane.translator,
            stash.timestamp,
            Clock::now(cx).as_millisecond(),
        );
        let mut bar = bar
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(text(stash.message.clone())),
            )
            .child(badge("stash-base").label(base).data_font(true));
        if stash.included_untracked {
            bar = bar.child(badge("stash-untracked-badge").label(t(
                cx,
                git::STASH_UNTRACKED_EXAMPLE,
                &[],
            )));
        }
        let bar = bar.child(div().text_color(colours::FG_SUBTLE.hsla()).child(text(age)));
        mark("detail-head", bar).into_any_element()
    }

    fn failed(&self, message: Message, error: &str, cx: &Context<Self>) -> String {
        t(cx, message, &[("error", Arg::from(error))])
    }
}

impl FilePane for LocalPane {
    fn open_file(&mut self, file: usize, pinned: bool, cx: &mut Context<Self>) {
        let Some(path) = self.pane.path(file, cx) else {
            return;
        };
        let stash = self.stash(cx);
        let Some(host) = self.pane.host(cx) else {
            return;
        };
        let Some(stash) = stash else {
            host.open_working_diff(&path, cx);
            return;
        };
        let open = host.open_in_editor(
            CommitFile {
                sha: stash.sha,
                path: path.clone(),
                parent_index: Some(0),
                pinned,
                fallback_sha: stash.untracked_sha,
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let Err(error) = open.await else { return };
            this.update(cx, |_, cx| {
                cx.emit(PaneEvent::Say(opened(&path, Some(error), cx)));
            })
            .ok();
        })
        .detach();
    }

    fn file_menu(
        &mut self,
        file: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(path) = self.pane.path(file, cx) else {
            return;
        };
        let copy = copy_path_item(path, cx);
        overlays::open_menu(window, at, vec![copy], cx);
    }
}

impl Render for LocalPane {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.pane.session.read(cx);
        let working = session.working.read(cx);
        let selected = working.selected();
        let error = if selected {
            working.error().map(str::to_owned)
        } else {
            session.stashes.read(cx).error().map(str::to_owned)
        };
        let loading = !selected && session.stashes.read(cx).changes().is_none();
        let mut pane = div().flex().flex_col().size_full().min_h_0();
        if let Some(error) = error.as_deref().filter(|_| !selected) {
            let message = self.failed(git::STASH_LOAD_ERROR_ERROR, error, cx);
            pane = pane.child(alert(AlertVariant::Error).strip(true).child(text(message)));
        }
        pane = pane.child(self.head(cx));
        pane = match error.filter(|_| selected) {
            Some(error) => pane.child(
                empty_state(t(cx, common::STATE_LOAD_FAILED_TITLE, &[]))
                    .icon("warning")
                    .description(self.failed(git::DETAIL_WORKING_ERROR, &error, cx)),
            ),
            None if loading => pane.child(
                div()
                    .p(px(lengths::S_4))
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, common::STATE_LOADING_LOADING, &[]))),
            ),
            None => pane.child(div().flex_1().min_h_0().child(self.pane.tree.clone())),
        };
        mark("detail-pane", pane)
    }
}

impl RepoGraphView {
    /// The lane and colour of the checked-out commit's row, when it is loaded.
    fn head_node(&self, cx: &App) -> Option<(u32, u32)> {
        let graph = self.session.read(cx).graph.read(cx);
        let store = graph.store();
        let row = (0..store.len().min(HEAD_SCAN_LIMIT)).find(|&row| {
            store.decorations(row).iter().any(|decoration| {
                matches!(
                    decoration,
                    DecorationRef::Head | DecorationRef::Branch { is_head: true, .. }
                )
            })
        })?;
        let display = graph.order().plan().display_row_of(row)?;
        let layout = graph.layout();
        (display < layout.row_count()).then(|| (layout.lane_of(display), layout.color_of(display)))
    }

    /// Pinned above the rows, so the working tree needs no synthetic one.
    pub(crate) fn uncommitted_strip(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let status = self.session.read(cx).ops.read(cx).status()?;
        if status.is_clean {
            return None;
        }
        let counts = &status.counts;
        let total = counts.staged + counts.unstaged + counts.untracked + counts.unmerged;
        let mut paths = status.dirty_paths.join("\n");
        if status.dirty_truncated {
            paths.push_str("\n\u{2026}");
        }
        let label = t(
            cx,
            git::STRIP_UNCOMMITTED_COUNT_LABEL,
            &[("count", Arg::from(total))],
        );
        let mut node = div().flex_none().h_full().w(px(self.fit.graph));
        if let Some((lane, color)) = self.head_node(cx) {
            node = node.child(kira_graph::working_node(lane_colors(), lane, color));
        }
        let focus = focus_for(&"uncommitted-strip".into(), window, cx);
        let view = cx.weak_entity();
        let strip = pressable(
            "uncommitted-strip",
            &focus,
            false,
            Some(std::rc::Rc::new(move |_: &mut Window, cx: &mut App| {
                view.update(cx, |this, cx| this.select_working(cx)).ok();
            })),
        )
        .role(Role::Button)
        .aria_label(label.clone())
        .flex()
        .flex_none()
        .items_center()
        .w_full()
        .h(px(row_metrics(cx).compact))
        .child(node)
        .child(mark(
            "uncommitted-strip-label",
            div()
                .id("uncommitted-strip-text")
                .min_w_0()
                .truncate()
                .text_color(colours::FG_MUTED.hsla())
                .tooltip(tooltip(paths, None))
                .child(text(label)),
        ));
        Some(
            mark("uncommitted-strip", strip)
                .focus(&focus)
                .into_any_element(),
        )
    }

    fn select_working(&mut self, cx: &mut Context<Self>) {
        let working = self.session.read(cx).working.clone();
        working.update(cx, |working, cx| working.select(true, cx));
        self.set_detail_open(true, cx);
        cx.notify();
    }

    /// Whether the detail region shows the working tree or a stash instead of a commit.
    pub(crate) fn shows_local(&self, cx: &App) -> bool {
        let session = self.session.read(cx);
        session.working.read(cx).selected() || session.stashes.read(cx).selected().is_some()
    }
}
