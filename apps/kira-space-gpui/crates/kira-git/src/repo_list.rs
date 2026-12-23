//! The Git module's side panel: the code repositories, opened by a click.

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, Render, Role, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, px,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::repos::CodeRepos;
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::view::overlays;
use kira_core::workspace::{WorkspaceStore, repo_id_of_workspace};
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button};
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

impl RepoList {
    /// Close is offered while the repository is open.
    fn row_menu(&self, id: &str, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.workspace.read(cx).open_repos().iter().any(|r| r == id) {
            return;
        }
        let workspace = self.workspace.downgrade();
        let id = id.to_owned();
        let entry = Entry {
            id: "close".into(),
            test_id: None,
            label: t(cx, common::ACTION_CLOSE_LABEL, &[]).into(),
            detail: None,
            icon: Some("close".into()),
            swatch: None,
            hint: None,
            disabled: false,
        };
        let close = MenuItem::item(entry, move |cx| {
            workspace
                .update(cx, |w, cx| w.close_repo_workspace(&id, cx))
                .ok();
        });
        overlays::open_menu(window, at, vec![close], cx);
    }
}

impl Render for RepoList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let records = &self.repos.read(cx).records;
        let active = repo_id_of_workspace(self.workspace.read(cx).active()).map(str::to_owned);
        let mut list = div()
            .id("repo-list")
            .role(Role::ListBox)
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
                .role(Role::ListBoxOption)
                .aria_selected(selected)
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
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener({
                        let id = repo.id.clone();
                        move |this, event: &MouseDownEvent, window, cx| {
                            this.row_menu(&id, event.position, window, cx);
                        }
                    }),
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
        // The panel's one tab until review lands beside it.
        let tab = action_button("git-panel-tab-repos")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .label(label.clone())
            .pressed(true);
        div()
            .flex()
            .flex_col()
            .size_full()
            .child(div().flex().flex_none().px(px(lengths::S_2)).child(tab))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .child(mark("repo-section", list).data("name", label)),
            )
    }
}
