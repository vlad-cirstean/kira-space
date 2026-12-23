//! The Git module's side panel: the code repositories, opened by a click.

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use kira_core::repos::CodeRepos;
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::workspace::{WorkspaceStore, repo_id_of_workspace};
use kira_i18n::messages::catalog::{common, space};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};

pub(crate) struct RepoList {
    repos: Entity<CodeRepos>,
    workspace: Entity<WorkspaceStore>,
    _subscriptions: [Subscription; 2],
}

impl RepoList {
    pub(crate) fn new(win: &SliceWindow, cx: &mut Context<Self>) -> Self {
        let repos = Shared::<CodeRepos>::get(cx);
        let workspace = win.stores.workspace.clone();
        let subscriptions = [
            cx.observe(&repos, |_, _, cx| cx.notify()),
            cx.observe(&workspace, |_, _, cx| cx.notify()),
        ];
        Self {
            repos,
            workspace,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for RepoList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let records = &self.repos.read(cx).records;
        let active = repo_id_of_workspace(self.workspace.read(cx).active()).map(str::to_owned);
        let mut list = div()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .text_size(px(lengths::FONT_SIZE));
        if records.is_empty() {
            list = list.child(
                div()
                    .p(px(lengths::S_4))
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, space::REPO_PANEL_IMPORT_PROMPT_EMPTY_HINT, &[]))),
            );
        }
        for (index, repo) in records.iter().enumerate() {
            let selected = active.as_deref() == Some(repo.id.as_str());
            let id = repo.id.clone();
            let mut row = div()
                .id(("repo", index))
                .flex()
                .items_center()
                .gap(px(lengths::S_4))
                .h(px(lengths::ROW_HEIGHT))
                .px(px(lengths::S_4))
                .cursor_pointer()
                .child(icon("source-control"))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .child(text(repo.name.clone())),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.workspace
                        .update(cx, |w, cx| w.open_repo_workspace(&id, cx));
                }));
            row = if selected {
                row.bg(colours::SELECT.hsla())
            } else {
                row.hover(|s| s.bg(colours::BG_ELEVATED.hsla()))
            };
            list = list.child(
                mark("repo-row", row)
                    .data("repo-id", repo.id.clone())
                    .data("hue", repo.color.clone())
                    .flag("selected", selected),
            );
        }
        let label = t(cx, common::MODULE_REPOSITORIES_LABEL, &[]);
        div()
            .size_full()
            .child(mark("repo-section", list).data("name", label))
    }
}
