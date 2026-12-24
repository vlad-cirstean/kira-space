//! The Git module's side panel: the code repositories, opened by a click or Enter.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Pixels, Point, Render, Role, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, div, px,
};
use gpui_component::input::SelectAll;
use gpui_component::input::{InputEvent, InputState};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::repos::CodeRepos;
use kira_core::slices::SliceWindow;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::view::overlays;
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_core::workspace::{WorkspaceStore, repo_id_of_workspace};
use kira_git_state::repo_heads::RepoHeads;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::{ButtonSize, ButtonVariant, action_button, empty_state};
use kira_ui::forms::search_field;
use kira_ui::icon::icon;
use kira_ui::list::{ListHandle, ListRow, virtual_list};
use kira_ui::mark::{mark, text};
use kira_ui::tokens::{colours, lengths};
use kira_wire::model::CodeRepo;

pub(crate) struct RepoList {
    repos: Entity<CodeRepos>,
    workspace: Entity<WorkspaceStore>,
    heads: Entity<RepoHeads>,
    list: ListHandle,
    search: Entity<InputState>,
    searching: bool,
    show_hidden: bool,
    active: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl RepoList {
    pub(crate) fn new(win: &SliceWindow, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let repos = Shared::<CodeRepos>::get(cx);
        let workspace = win.stores.workspace.clone();
        let heads = cx.new(|cx| RepoHeads::new(&win.key, cx));
        let search = cx.new(|cx| InputState::new(window, cx));
        let subscriptions = vec![
            cx.observe(&repos, |this: &mut Self, _, cx| {
                this.list_heads(cx);
                this.hold_open(cx);
                cx.notify();
            }),
            cx.observe(&workspace, |this: &mut Self, _, cx| {
                this.hold_open(cx);
                this.follow_active(cx);
                cx.notify();
            }),
            cx.observe(&heads, |_, _, cx| cx.notify()),
            cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            repos,
            workspace,
            heads,
            list: ListHandle::new(),
            search,
            searching: false,
            show_hidden: false,
            active: None,
            _subscriptions: subscriptions,
        };
        this.list_heads(cx);
        this.hold_open(cx);
        this.follow_active(cx);
        this
    }

    fn list_heads(&mut self, cx: &mut Context<Self>) {
        let repos = self.repos.read(cx);
        if repos.listed().is_none() {
            return;
        }
        let known: Vec<String> = repos.records.iter().map(|r| r.id.clone()).collect();
        let listed = repos
            .records
            .iter()
            .filter(|r| self.show_hidden || !r.hidden)
            .map(|r| r.id.clone())
            .collect();
        self.heads
            .update(cx, |heads, cx| heads.set_repos(&known, listed, cx));
    }

    fn hold_open(&mut self, cx: &mut Context<Self>) {
        let repos = self.repos.read(cx);
        let open: Vec<(String, String)> = self
            .workspace
            .read(cx)
            .open_repos()
            .iter()
            .filter_map(|id| Some((id.clone(), repos.record(id)?.root.clone())))
            .collect();
        self.heads.update(cx, |heads, cx| heads.set_open(&open, cx));
    }

    /// The roving row follows a workspace switched from elsewhere.
    fn follow_active(&mut self, cx: &mut Context<Self>) {
        let active = repo_id_of_workspace(self.workspace.read(cx).active()).map(str::to_owned);
        if active != self.active {
            if let Some(id) = &active {
                self.list.set_active(id.clone());
            }
            self.active = active;
        }
    }

    /// The top-level repositories, the hidden ones on request.
    fn shown(&self, cx: &App) -> Vec<CodeRepo> {
        let query = self.search.read(cx).value().trim().to_lowercase();
        let heads = self.heads.read(cx);
        self.repos
            .read(cx)
            .records
            .iter()
            .filter(|r| !heads.is_nested(&r.id))
            .filter(|r| self.show_hidden || !r.hidden)
            .filter(|r| !self.searching || r.name.to_lowercase().contains(&query))
            .cloned()
            .collect()
    }

    fn has_hidden(&self, cx: &App) -> bool {
        let heads = self.heads.read(cx);
        self.repos
            .read(cx)
            .records
            .iter()
            .any(|r| r.hidden && !heads.is_nested(&r.id))
    }

    fn open(&mut self, id: &str, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |w, cx| w.open_repo_workspace(id, cx));
    }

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

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.weak_entity();
        // The panel's one tab until review lands beside it.
        let tab = action_button("git-panel-tab-repos")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .label(t(cx, common::MODULE_REPOSITORIES_LABEL, &[]))
            .pressed(true);
        let search_label = if self.searching {
            common::ACTION_HIDE_SEARCH_LABEL
        } else {
            common::ACTION_SEARCH_LABEL
        };
        let search = action_button("toggle-search")
            .size(ButtonSize::IconSm)
            .icon("search")
            .name(t(cx, search_label, &[]))
            .pressed(self.searching)
            .on_press(press(view.clone(), |this, window, cx| {
                this.searching = !this.searching;
                this.search.update(cx, |search, cx| {
                    search.set_value("", window, cx);
                    if this.searching {
                        search.focus(window, cx);
                    }
                });
            }));
        let mut header = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_2))
            .child(tab)
            .child(div().flex_1())
            .child(search);
        if self.show_hidden || self.has_hidden(cx) {
            let label = if self.show_hidden {
                space::REPO_PANEL_HIDE_HIDDEN_TOOLTIP
            } else {
                space::REPO_PANEL_SHOW_HIDDEN_TOOLTIP
            };
            header = header.child(
                action_button("repos-show-hidden")
                    .size(ButtonSize::IconSm)
                    .icon(if self.show_hidden {
                        "eye"
                    } else {
                        "eye-closed"
                    })
                    .name(t(cx, label, &[]))
                    .pressed(self.show_hidden)
                    .on_press(press(view, |this, _, cx| {
                        this.show_hidden = !this.show_hidden;
                        this.list_heads(cx);
                    })),
            );
        }
        header
    }

    fn rows(&self, shown: Vec<CodeRepo>, cx: &mut Context<Self>) -> impl IntoElement {
        let list_rows: Vec<ListRow> = shown
            .iter()
            .map(|repo| {
                let mut row = ListRow::new(repo.id.clone(), "repo-row");
                row.label = Some(repo.name.clone().into());
                row
            })
            .collect();
        let shown = Rc::new(shown);
        let view = cx.weak_entity();
        let (repos, heads) = (shown.clone(), self.heads.clone());
        let active = self.active.clone();
        let list = virtual_list(
            "repo-list",
            list_rows,
            px(lengths::ROW_HEIGHT),
            move |at, _, cx| {
                let repo = &repos[at.index];
                let selected = active.as_deref() == Some(repo.id.as_str());
                row(repo, selected, heads.read(cx).label(&repo.id, cx))
            },
        );
        let picked = |view: WeakEntity<Self>, shown: Rc<Vec<CodeRepo>>| {
            move |index: usize, _: &mut Window, cx: &mut App| {
                if let Some(repo) = shown.get(index) {
                    view.update(cx, |this, cx| this.open(&repo.id, cx)).ok();
                }
            }
        };
        let menu = {
            let (view, shown) = (view.clone(), shown.clone());
            move |index: usize, at: Point<Pixels>, window: &mut Window, cx: &mut App| {
                if let Some(repo) = shown.get(index) {
                    view.update(cx, |this, cx| this.row_menu(&repo.id, at, window, cx))
                        .ok();
                }
            }
        };
        list.handle(&self.list)
            .on_select(picked(view.clone(), shown.clone()))
            .on_open(picked(view, shown))
            .on_menu(menu)
    }
}

/// A button's handler over the list, which redraws after it.
fn press(
    view: WeakEntity<RepoList>,
    f: impl Fn(&mut RepoList, &mut Window, &mut Context<RepoList>) + 'static,
) -> impl Fn(&mut Window, &mut App) + 'static {
    move |window, cx| {
        view.update(cx, |this, cx| {
            f(this, window, cx);
            cx.notify();
        })
        .ok();
    }
}

fn row(repo: &CodeRepo, selected: bool, head: String) -> gpui::AnyElement {
    let mut body = div()
        .id(gpui::SharedString::from(repo.id.clone()))
        .role(Role::ListBoxOption)
        .aria_selected(selected)
        .flex()
        .items_center()
        .gap(px(lengths::S_4))
        .size_full()
        .px(px(lengths::S_4))
        .cursor_pointer()
        .child(icon("source-control"))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(text(repo.name.clone())),
        );
    if repo.hidden {
        body = body.child(mark("repo-hidden-mark", div().child(icon("eye-closed"))));
    }
    if !head.is_empty() {
        body = body.child(mark(
            "repo-head",
            div()
                .max_w(gpui::relative(5.0 / 12.0))
                .truncate()
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(head)),
        ));
    }
    body = if selected {
        body.bg(colours::SELECT.hsla())
    } else {
        body.hover(|s| s.bg(colours::BG_ELEVATED.hsla()))
    };
    mark("repo-row", body)
        .data("repo-id", repo.id.clone())
        .data("hue", repo.color.clone())
        .flag("selected", selected)
        .into_any_element()
}

impl PanelSearch for RepoList {
    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.repos.read(cx).records.is_empty() {
            return;
        }
        self.searching = true;
        self.search
            .update(cx, |search, cx| search.focus(window, cx));
        window.defer(cx, |window, cx| {
            window.dispatch_action(Box::new(SelectAll), cx);
        });
        cx.notify();
    }

    fn type_search(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_search(window, cx);
        let value = format!("{}{text}", self.search.read(cx).value());
        self.search
            .update(cx, |search, cx| search.set_value(&value, window, cx));
    }

    fn search_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        let search = self.search.read(cx).presentation();
        search.focus_handle().is_focused(window)
    }
}

impl Render for RepoList {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self.content(cx);
        panel_search(div().size_full(), cx).child(content)
    }
}

impl RepoList {
    fn content(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let shown = self.shown(cx);
        let records = self.repos.read(cx).records.is_empty();
        let mut panel = div()
            .flex()
            .flex_col()
            .size_full()
            .text_size(px(lengths::FONT_SIZE))
            .child(self.header(cx));
        if records {
            return panel.child(
                div()
                    .p(px(lengths::S_4))
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, space::REPO_PANEL_IMPORT_PROMPT_EMPTY_HINT, &[]))),
            );
        }
        if self.searching {
            panel = panel.child(div().flex_none().p(px(lengths::S_2)).child(search_field(
                "tree-search",
                &self.search,
                t(cx, common::ACTION_SEARCH_LABEL, &[]),
                t(cx, common::ACTION_CLEAR_LABEL, &[]),
            )));
        }
        // Every repository hidden: empty by choice, not for lack of imports.
        if shown.is_empty() && !self.searching && self.has_hidden(cx) {
            return panel.child(mark(
                "repos-all-hidden",
                empty_state(t(cx, space::REPO_PANEL_ALL_HIDDEN_TITLE, &[]))
                    .icon("eye-closed")
                    .description(t(cx, space::REPO_PANEL_ALL_HIDDEN_DESCRIPTION, &[])),
            ));
        }
        let label = t(cx, common::MODULE_REPOSITORIES_LABEL, &[]);
        panel.child(
            div().flex_1().min_h_0().child(
                mark(
                    "repo-section",
                    div().size_full().child(self.rows(shown, cx)),
                )
                .data("name", label),
            ),
        )
    }
}
