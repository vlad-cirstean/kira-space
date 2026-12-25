//! The Repositories page: the repo list, each repo's identity and settings file, and the scan
//! folders.

use kira_ui::scale::{Dot, Space, Width};
use kira_ui::style::KiraStyle as _;
use std::rc::Rc;

use crate::confirm::ask_discard;
use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, Role, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div,
};
use kira_core::ade_pages::{RepoFileRef, RepoFileSlot, RepoFileView};
use kira_core::behaviour::action::AsyncAction;
use kira_core::dialogs::confirm::{Choice, ConfirmDialog, Question};
use kira_core::repos::CodeRepos;
use kira_core::repos::{remove_repo_question, set_repo_color};
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_core::view::overlays::OverlayRegistry;
use kira_core::view::swatch::swatch_row;
use kira_core::view::tree_panel::row_height;
use kira_core::workspace::WorkspaceStore;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{
    client::{self, Keep},
    key::Key,
    query::Query,
};
use kira_ui::controls::{ButtonSize, ButtonVariant, Hue, action_button, badge};
use kira_ui::forms::form_switch;
use kira_ui::list::{ListHandle, ListRow, virtual_list};
use kira_ui::overlay::tooltip_card;
use kira_ui::panel::panel;
use kira_ui::scroll::ThumbsOf as _;
use kira_ui::tokens::colours;
use kira_ui::{icon, mark, text};
use kira_wire::adewire::{FolderArgs, FolderHiddenArgs, PathArgs, Repo, ReposResult};
use kira_wire::bridge::{
    self, CodeWorkspaceIdArgs, CodeWorkspaceImportArgs, CodeWorkspaceSetHiddenArgs,
    FilesChooseFolderArgs,
};
use kira_wire::model::CodeRepo;
use kira_wire::repocfg;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Repos,
    Folders,
    Files,
}

struct Queries {
    repos: Query<ReposResult>,
    files: Query<repocfg::ListView>,
}

impl Queries {
    fn new(cx: &mut Context<ReposPage>) -> Result<Self, serde_json::Error> {
        Ok(Self {
            repos: Query::new(
                &Key::new(bridge::ADE_TASK_SERVICE_REPOS, &[])?,
                Keep::Idle,
                cx,
            ),
            files: Query::new(
                &Key::new(bridge::REPO_CONFIG_SERVICE_LIST, &[])?,
                Keep::Idle,
                cx,
            ),
        })
    }
}

pub(crate) struct ReposPage {
    queries: Option<Queries>,
    code: Option<Entity<CodeRepos>>,
    workspace: Entity<WorkspaceStore>,
    window: AnyWindowHandle,
    tab: Tab,
    selected: Option<String>,
    picked_file: String,
    list: ListHandle,
    scroll: ScrollHandle,
    save_failed: bool,
    /// The settings editor of the shown repo or file, keyed by it.
    editor: Option<(String, RepoFileView)>,
    /// The one write in flight; its failure shows above the page.
    action: AsyncAction,
    note: String,
    _subscriptions: Vec<Subscription>,
}

impl ReposPage {
    pub(crate) fn new(
        workspace: Entity<WorkspaceStore>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let queries = Queries::new(cx)
            .map_err(|error| kira_core::log::warn("ade", "repo page reads", Some(&error)))
            .ok();
        let code = Shared::<CodeRepos>::try_get(cx);
        let mut subscriptions = Vec::new();
        if let Some(queries) = &queries {
            subscriptions.extend([queries.repos.observe(cx), queries.files.observe(cx)]);
        }
        subscriptions.extend(
            code.as_ref()
                .map(|code| cx.observe(code, |_, _, cx| cx.notify())),
        );
        Self {
            queries,
            code,
            workspace,
            window: window.window_handle(),
            tab: Tab::Repos,
            selected: None,
            picked_file: String::new(),
            list: ListHandle::new(),
            scroll: ScrollHandle::new(),
            save_failed: false,
            editor: None,
            action: AsyncAction::default(),
            note: String::new(),
            _subscriptions: subscriptions,
        }
    }

    fn records<'a>(&self, cx: &'a App) -> &'a [CodeRepo] {
        self.code
            .as_ref()
            .map_or(&[], |code| code.read(cx).records.as_slice())
    }

    fn current(&self, cx: &App) -> Option<CodeRepo> {
        let records = self.records(cx);
        records
            .iter()
            .find(|r| Some(&r.id) == self.selected.as_ref())
            .or_else(|| records.first())
            .cloned()
    }

    fn config(&self, id: &str, cx: &App) -> Option<Repo> {
        let repos = self.queries.as_ref()?.repos.state(cx).data?;
        repos.repos.iter().find(|r| r.code_repo_id == id).cloned()
    }

    /// Files that configure no listed repo.
    fn other_files(&self, cx: &App) -> Vec<repocfg::FileItem> {
        self.queries
            .as_ref()
            .and_then(|q| q.files.state(cx).data)
            .map_or_else(Vec::new, |view| {
                view.files
                    .iter()
                    .filter(|f| f.repo.is_empty())
                    .cloned()
                    .collect()
            })
    }

    /// Runs `then` now, or once the user discards the unsaved settings.
    pub(crate) fn leave(
        &mut self,
        then: impl FnOnce(&mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let dirty = self.editor.as_ref().is_some_and(|(_, e)| (e.dirty)(cx));
        if !dirty {
            then(self, cx);
            return;
        }
        let page = cx.weak_entity();
        ask_discard(
            self.window.window_id(),
            space::ADE_REPOS_DISCARD_CONFIRM_BODY,
            cx,
            move |cx| {
                page.update(cx, |this, cx| {
                    this.editor = None;
                    then(this, cx);
                    cx.notify();
                })
                .ok();
            },
        );
    }

    fn confirm_with(
        &self,
        question: Question,
        cx: &mut Context<Self>,
        answer: impl FnOnce(Choice, &mut App) + 'static,
    ) {
        let Some(overlays) = OverlayRegistry::of(self.window.window_id(), cx) else {
            return;
        };
        overlays
            .confirm
            .update(cx, |dialog: &mut ConfirmDialog, cx| {
                dialog.ask(question, answer, cx);
            });
    }

    /// Shows the Repos tab, on `repo_id` when named.
    pub(crate) fn show(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.leave(
            move |this, cx| {
                this.tab = Tab::Repos;
                if let Some(id) = repo_id {
                    this.selected = Some(id);
                }
                cx.notify();
            },
            cx,
        );
    }

    fn set_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        if tab == self.tab {
            return;
        }
        self.leave(
            move |this, cx| {
                this.tab = tab;
                cx.notify();
            },
            cx,
        );
    }

    fn pick_repo(&mut self, id: String, cx: &mut Context<Self>) {
        if self.tab == Tab::Repos && self.selected.as_ref() == Some(&id) {
            return;
        }
        self.show(Some(id), cx);
    }

    fn pick_file(&mut self, file: String, cx: &mut Context<Self>) {
        if self.picked_file == file {
            return;
        }
        self.leave(
            move |this, cx| {
                this.picked_file = file;
                cx.notify();
            },
            cx,
        );
    }

    fn write<T: 'static>(
        &mut self,
        call: impl Future<Output = Result<T, kira_query::client::CallError>> + 'static,
        done: impl FnOnce(T, &mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.note.clear();
        self.action
            .run(cx, |this: &mut Self| &mut this.action, move |_| call, done);
        cx.notify();
    }

    fn upsert(&mut self, repo: CodeRepo, cx: &mut Context<Self>) {
        if let Some(code) = &self.code {
            code.update(cx, |repos, cx| {
                repos.upsert(repo);
                cx.notify();
            });
        }
    }

    fn set_color(&mut self, id: String, color: &str, cx: &mut Context<Self>) {
        let call = set_repo_color(id, color, cx);
        self.write(call.wait(), |repo, this, cx| this.upsert(repo, cx), cx);
    }

    /// Hiding also closes the repository's workspace.
    fn set_hidden(&mut self, id: String, hidden: bool, cx: &mut Context<Self>) {
        let args = CodeWorkspaceSetHiddenArgs { id, hidden };
        let call = client::call(bridge::CODE_WORKSPACE_SERVICE_SET_REPO_HIDDEN, (args,), cx);
        self.write(
            call.wait(),
            move |repo: CodeRepo, this, cx| {
                let id = repo.id.clone();
                this.upsert(repo, cx);
                if hidden {
                    this.workspace
                        .update(cx, |w, cx| w.close_repo_workspace(&id, cx));
                }
            },
            cx,
        );
    }

    fn choose_folder(
        &mut self,
        title: String,
        then: impl FnOnce(String, &mut Self, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let args = FilesChooseFolderArgs { title };
        let call = client::call(bridge::FILES_SERVICE_CHOOSE_FOLDER, (args,), cx);
        self.write(
            call.wait(),
            move |chosen, _this, cx| {
                if let Some(path) = kira_core::folder::picked(chosen) {
                    // The dialog's run is over, so the follow-up gets a run of its own.
                    let page = cx.weak_entity();
                    cx.defer(move |cx| {
                        page.update(cx, |this, cx| then(path, this, cx)).ok();
                    });
                }
            },
            cx,
        );
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let title = t(cx, space::ADE_REPOS_IMPORT_LABEL, &[]);
        self.choose_folder(
            title,
            |path, this, cx| {
                let args = CodeWorkspaceImportArgs { path };
                let call = client::call(bridge::CODE_WORKSPACE_SERVICE_IMPORT_REPO, (args,), cx);
                this.write(call.wait(), |repo, this, cx| this.upsert(repo, cx), cx);
            },
            cx,
        );
    }

    fn add_folder(&mut self, cx: &mut Context<Self>) {
        let title = t(cx, space::ADE_REPOS_ADD_FOLDER_TITLE, &[]);
        self.choose_folder(
            title,
            |path, this, cx| {
                let args = FolderArgs { path, watch: true };
                let call = client::call(bridge::ADE_TASK_SERVICE_ADD_FOLDER, (args,), cx);
                this.write(
                    call.wait(),
                    |result, this, cx| {
                        let count = i64::try_from(result.imported.len()).unwrap_or(i64::MAX);
                        this.note = t(
                            cx,
                            space::ADE_REPOS_IMPORTED_ANNOUNCE,
                            &[("count", count.into())],
                        );
                        cx.notify();
                    },
                    cx,
                );
            },
            cx,
        );
    }

    /// Asks first; the folder that imported the repository is named, as a rescan brings it back.
    fn confirm_remove(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let folder = self
            .config(&id, cx)
            .map(|c| c.source)
            .filter(|s| !s.is_empty() && s != "added");
        let question = remove_repo_question(name, folder, cx);
        let page = cx.weak_entity();
        self.confirm_with(question, cx, move |choice, cx| {
            if choice == Choice::Confirm {
                page.update(cx, |this, cx| this.remove(id, cx)).ok();
            }
        });
    }

    fn remove(&mut self, id: String, cx: &mut Context<Self>) {
        let args = CodeWorkspaceIdArgs { id: id.clone() };
        let call = client::call(bridge::CODE_WORKSPACE_SERVICE_REMOVE_REPO, (args,), cx);
        self.write(
            call.wait(),
            move |(), this, cx| {
                this.workspace
                    .update(cx, |w, cx| w.close_repo_workspace(&id, cx));
                if let Some(code) = &this.code {
                    code.update(cx, |repos, cx| {
                        repos.remove(&id);
                        cx.notify();
                    });
                }
            },
            cx,
        );
    }

    /// Builds the editor of `key` unless it is the one held.
    fn editor_of(
        &mut self,
        key: String,
        file: RepoFileRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.editor.as_ref().is_none_or(|(held, _)| *held != key) {
            let slot = cx.try_global::<RepoFileSlot>()?.0.clone();
            self.editor = Some((key, slot(file, window, cx)));
        }
        self.editor
            .as_ref()
            .map(|(_, e)| e.view.clone().into_any_element())
    }

    fn nav_button(
        &self,
        testid: &'static str,
        icon_name: &'static str,
        label: String,
        tab: Tab,
        cx: &mut Context<Self>,
    ) -> Div {
        let button = action_button(testid)
            .label(label)
            .icon(icon_name)
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .pressed(self.tab == tab)
            .on_press({
                let page = cx.weak_entity();
                move |_, cx| {
                    page.update(cx, |this, cx| this.set_tab(tab, cx)).ok();
                }
            });
        div().flex().child(button)
    }

    fn repo_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let records: Rc<Vec<CodeRepo>> = Rc::new(self.records(cx).to_vec());
        if records.is_empty() {
            return div()
                .pad_x(Space::S4)
                .pad_y(Space::S2)
                .text_color(colours::FG_MUTED.hsla())
                .child(text(t(cx, space::ADE_REPOS_EMPTY_EMPTY, &[])))
                .into_any_element();
        }
        let repos = self
            .queries
            .as_ref()
            .and_then(|q| q.repos.state(cx).data)
            .map(|r| r.repos.clone())
            .unwrap_or_default();
        let labels: Vec<(String, bool)> = records
            .iter()
            .map(|r| {
                let config = repos.iter().find(|c| c.code_repo_id == r.id);
                let nick = config.map_or("", |c| c.nickname.as_str());
                let label = if nick.is_empty() { &r.name } else { nick };
                (
                    label.to_owned(),
                    config.is_some_and(|c| c.problem.is_some()),
                )
            })
            .collect();
        let selected = self
            .current(cx)
            .filter(|_| self.tab == Tab::Repos)
            .map(|r| r.id);
        if let Some(id) = &selected {
            self.list.set_active(id.clone());
        }
        let rows: Vec<ListRow> = records
            .iter()
            .map(|r| ListRow::new(r.id.clone(), "ade-repos-repo"))
            .collect();
        let problem = t(cx, space::REPO_SETTINGS_FILE_PROBLEM_ARIA, &[]);
        let drawn = records.clone();
        let pick = |page: &Context<Self>| {
            let records = records.clone();
            let page = page.weak_entity();
            move |at: usize, _: &mut Window, cx: &mut App| {
                if let Some(repo) = records.get(at) {
                    let id = repo.id.clone();
                    page.update(cx, |this, cx| this.pick_repo(id, cx)).ok();
                }
            }
        };
        let list = self.list.clone();
        virtual_list("ade-repos-repos", rows, row_height(cx), move |at, _, cx| {
            let repo = &drawn[at.index];
            let (label, broken) = labels[at.index].clone();
            let chosen = selected.as_ref() == Some(&repo.id);
            // The one row in the tab order: the active one, else the first.
            let stop = at.active || (list.active().is_none() && at.index == 0);
            let focus = list.row_focus(&repo.id, stop, cx);
            let hue = Hue::from_name(kira_core::view::hue::resolved(&repo.color));
            let line = div()
                .id(("ade-repos-row", at.index))
                .role(Role::ListBoxOption)
                .aria_label(label.clone())
                .aria_selected(chosen)
                .track_focus(&focus)
                .flex()
                .items_center()
                .gap_by(Space::S2)
                .pad_x(Space::S3)
                .size_full()
                .map(|el| match hue.map(Hue::bands) {
                    Some((_, lifted)) if chosen => el.bg(lifted.hsla()),
                    Some((rest, lifted)) => {
                        el.bg(rest.hsla()).hover(move |el| el.bg(lifted.hsla()))
                    }
                    None => el
                        .when(chosen, |el| el.bg(colours::SELECT.hsla()))
                        .hover(|el| el.bg(colours::BG_INPUT.hsla())),
                })
                .child(div().flex_1().min_w_0().truncate().child(text(label)))
                .when(broken, |el| {
                    el.child(
                        mark(
                            "ade-repos-repo-problem",
                            div()
                                .size(Dot::Md.px())
                                .rounded_full()
                                .bg(colours::ERROR.hsla()),
                        )
                        .role(gpui::Role::Image, problem.clone()),
                    )
                })
                .when(repo.hidden, |el| el.child(icon("eye-closed")));
            mark("ade-repos-repo", line)
                .data("repo-id", repo.id.clone())
                .data(
                    "hue",
                    kira_core::view::hue::resolved(&repo.color).to_owned(),
                )
                .data("hidden", repo.hidden.to_string())
                .selected(chosen)
                .focus(&focus)
                .into_any_element()
        })
        .handle(&self.list)
        .on_select(pick(cx))
        .on_move(pick(cx))
        .into_any_element()
    }

    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let page = cx.weak_entity();
        let import = action_button("ade-repos-import")
            .label(t(cx, space::ADE_REPOS_IMPORT_LABEL, &[]))
            .icon("repo")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .on_press(move |_, cx| {
                page.update(cx, |this, cx| this.import(cx)).ok();
            });
        let count = self.other_files(cx).len();
        let folders = self.nav_button(
            "ade-repos-tab-folders",
            "folder",
            t(cx, space::ADE_REPOS_SCAN_FOLDERS_LABEL, &[]),
            Tab::Folders,
            cx,
        );
        let files = self
            .nav_button(
                "ade-repos-tab-files",
                "files",
                t(cx, space::REPO_SETTINGS_FILE_OTHER_FILES_LABEL, &[]),
                Tab::Files,
                cx,
            )
            .when(count > 0, |el| {
                el.child(mark(
                    "ade-repos-files-count",
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(count.to_string())),
                ))
            });
        let body = div()
            .flex()
            .flex_col()
            .size_full()
            .child(div().flex_1().min_h_0().child(self.repo_list(cx)))
            .child(folders)
            .child(files);
        div().wide(Width::W75).flex_none().child(
            panel(
                "ade-repos-nav",
                t(cx, common::MODULE_REPOSITORIES_LABEL, &[]),
            )
            .action(import)
            .body(body),
        )
    }

    fn kv(testid: &'static str, label: String, value: String) -> Div {
        div()
            .flex()
            .gap_by(Space::S3)
            .child(
                div()
                    .wide(Width::W24)
                    .flex_none()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(label)),
            )
            .child(mark(testid, div().min_w_0().child(text(value))).font_data())
    }

    fn identity(&self, repo: &Repo, color: &str, cx: &mut Context<Self>) -> impl IntoElement {
        let source = if repo.source == "added" {
            t(cx, space::REPO_CONFIG_SOURCE_ADDED_STATUS, &[])
        } else {
            t(
                cx,
                space::REPO_CONFIG_SOURCE_IMPORTED_STATUS,
                &[("source", repo.source.clone().into())],
            )
        };
        let used = if repo.used_by_tasks {
            space::REPO_CONFIG_SOURCE_USED_ON_PLAN_STATUS
        } else {
            space::REPO_CONFIG_SOURCE_NOT_ON_PLAN_STATUS
        };
        let source = t(
            cx,
            common::DOT_PAIR_LABEL,
            &[
                ("first", source.into()),
                ("second", t(cx, used, &[]).into()),
            ],
        );
        let page = cx.weak_entity();
        let id = repo.code_repo_id.clone();
        let swatches = swatch_row(
            "repo-color",
            color,
            move |name, _, cx| {
                let id = id.clone();
                page.update(cx, |this, cx| this.set_color(id, name, cx))
                    .ok();
            },
            cx,
        );
        mark(
            "repo-config",
            div()
                .flex()
                .flex_col()
                .gap_by(Space::S3)
                .child(text(t(cx, common::FIELD_COLOUR_LABEL, &[])))
                .child(swatches)
                .child(Self::kv(
                    "repo-full",
                    t(cx, space::REPO_CONFIG_REPOSITORY_LABEL, &[]),
                    repo.name.clone(),
                ))
                .child(Self::kv(
                    "repo-path",
                    t(cx, common::PATH_LABEL, &[]),
                    repo.path.clone(),
                ))
                .child(Self::kv(
                    "repo-source",
                    t(cx, common::FIELD_SOURCE_LABEL, &[]),
                    source,
                )),
        )
    }

    fn repo_head(&self, repo: &CodeRepo, cx: &mut Context<Self>) -> impl IntoElement {
        let config = self.config(&repo.id, cx);
        let toggle = {
            let (page, id, hide) = (cx.weak_entity(), repo.id.clone(), !repo.hidden);
            let tip = if repo.hidden {
                space::ADE_REPOS_SHOW_TOOLTIP
            } else {
                space::ADE_REPOS_HIDE_TOOLTIP
            };
            let label = t(cx, tip, &[]);
            action_button("ade-repos-repo-hide")
                .label(label.clone())
                .tooltip(tooltip_card(label))
                .icon(if repo.hidden { "eye" } else { "eye-closed" })
                .variant(ButtonVariant::Toolbar)
                .pressed(repo.hidden)
                .on_press(move |_, cx| {
                    let id = id.clone();
                    page.update(cx, |this, cx| this.set_hidden(id, hide, cx))
                        .ok();
                })
        };
        let remove = {
            let (page, id, name) = (cx.weak_entity(), repo.id.clone(), repo.name.clone());
            let label = t(cx, space::ADE_REPOS_REMOVE_TOOLTIP, &[]);
            action_button("ade-repos-repo-remove")
                .label(label.clone())
                .tooltip(tooltip_card(label))
                .icon("trash")
                .variant(ButtonVariant::Toolbar)
                .on_press(move |_, cx| {
                    let (id, name) = (id.clone(), name.clone());
                    page.update(cx, |this, cx| this.confirm_remove(id, name, cx))
                        .ok();
                })
        };
        let source = config.map(|c| {
            if c.source == "added" {
                t(cx, common::ADDED_STATUS, &[])
            } else {
                let trimmed = c.source.trim_end_matches(['/', '\\']);
                trimmed
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(trimmed)
                    .to_owned()
            }
        });
        let head = div()
            .flex()
            .items_center()
            .gap_by(Space::S2)
            .child(icon("repo"))
            .child(mark(
                "ade-repos-selected",
                div().child(text(repo.name.clone())),
            ))
            .children(source.map(|s| badge("ade-repos-repo-source").label(s)))
            .when(repo.hidden, |el| {
                el.child(badge("ade-repos-repo-hidden-badge").label(t(
                    cx,
                    space::COMMON_HIDDEN_STATUS,
                    &[],
                )))
            })
            .child(div().flex_1())
            .child(toggle)
            .child(remove);
        let head = head
            .pad_x(Space::S2)
            .pad_y(Space::S1)
            .when_some(kira_core::view::hue::band(&repo.color), |el, (rest, _)| {
                el.bg(rest.hsla())
            });
        mark("ade-repos-repo-head", head)
            .data("repo-id", repo.id.clone())
            .data(
                "hue",
                kira_core::view::hue::resolved(&repo.color).to_owned(),
            )
    }

    fn repo_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let body = div().flex().flex_col().gap_by(Space::S4);
        let Some(repo) = self.current(cx) else {
            return body.child(div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                cx,
                space::ADE_REPOS_CONFIGURE_HINT_EMPTY_HINT,
                &[],
            ))));
        };
        let head = self.repo_head(&repo, cx).into_any_element();
        let Some(config) = self.config(&repo.id, cx) else {
            return body.child(head);
        };
        let identity = self.identity(&config, &repo.color, cx).into_any_element();
        let file = RepoFileRef {
            path: repo.repo_id.clone(),
            file: String::new(),
        };
        let editor = self.editor_of(format!("repo:{}", repo.id), file, window, cx);
        body.child(head).child(identity).children(editor)
    }

    fn files_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let files = self.other_files(cx);
        let muted = |line: String| div().text_color(colours::FG_MUTED.hsla()).child(text(line));
        let mut body = div().flex().flex_col().gap_by(Space::S3).child(muted(t(
            cx,
            space::REPO_SETTINGS_FILE_OTHER_FILES_HINT,
            &[],
        )));
        let picked = files
            .iter()
            .find(|f| f.file == self.picked_file)
            .or_else(|| files.first())
            .cloned();
        let Some(picked) = picked else {
            return body.child(muted(t(
                cx,
                space::REPO_SETTINGS_FILE_OTHER_FILES_EMPTY,
                &[],
            )));
        };
        let tabs = files.iter().map(|f| {
            let (page, file) = (cx.weak_entity(), f.file.clone());
            let name = f.file.rsplit('/').next().unwrap_or(&f.file);
            let name = name.strip_suffix(".yaml").unwrap_or(name).to_owned();
            action_button(format!("ade-repos-file-{}", f.file))
                .label(name)
                .icon(if f.problem.is_some() { "error" } else { "file" })
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .pressed(f.file == picked.file)
                .on_press(move |_, cx| {
                    let file = file.clone();
                    page.update(cx, |this, cx| this.pick_file(file, cx)).ok();
                })
        });
        body = body.child(div().flex().flex_wrap().gap_by(Space::S1).children(tabs));
        let file = RepoFileRef {
            path: picked.path.clone(),
            file: picked.file.clone(),
        };
        let editor = self.editor_of(format!("file:{}", picked.file), file, window, cx);
        body.children(editor)
    }

    fn folders_body(&self, cx: &mut Context<Self>) -> Div {
        let folders = self
            .queries
            .as_ref()
            .and_then(|q| q.repos.state(cx).data)
            .map(|r| r.folders.clone())
            .unwrap_or_default();
        let page = cx.weak_entity();
        let add = action_button("ade-repos-add-folder")
            .label(t(cx, space::ADE_REPOS_ADD_FOLDER_LABEL, &[]))
            .icon("folder")
            .variant(ButtonVariant::Toolbar)
            .size(ButtonSize::Kira)
            .pending(self.action.pending())
            .on_press(move |_, cx| {
                page.update(cx, |this, cx| this.add_folder(cx)).ok();
            });
        let head = div()
            .flex()
            .items_center()
            .gap_by(Space::S2)
            .child(
                div()
                    .flex_1()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, space::ADE_REPOS_FOLDERS_HINT_HINT, &[]))),
            )
            .child(add);
        let note = (!self.note.is_empty())
            .then(|| mark("ade-repos-note", div().child(text(self.note.clone()))));
        let body = div()
            .flex()
            .flex_col()
            .gap_by(Space::S2)
            .child(head)
            .children(note);
        if folders.is_empty() {
            return body.child(div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                cx,
                space::ADE_REPOS_NO_FOLDERS_EMPTY,
                &[],
            ))));
        }
        let rows: Vec<AnyElement> = folders
            .iter()
            .enumerate()
            .map(|(at, folder)| {
                let repos = t(
                    cx,
                    space::ADE_REPOS_FOLDER_REPO_COUNT_LABEL,
                    &[("count", folder.repo_count.into())],
                );
                let count = if folder.hidden_count > 0 {
                    let hidden = t(
                        cx,
                        space::ADE_REPOS_FOLDER_HIDDEN_COUNT_LABEL,
                        &[("count", folder.hidden_count.into())],
                    );
                    t(
                        cx,
                        common::DOT_PAIR_LABEL,
                        &[("first", repos.into()), ("second", hidden.into())],
                    )
                } else {
                    repos
                };
                let watch = {
                    let (page, path) = (cx.weak_entity(), folder.path.clone());
                    form_switch(
                        "ade-repos-folder-watch",
                        t(cx, space::ADE_REPOS_FOLDER_WATCH_LABEL, &[]),
                    )
                    .checked(folder.watch)
                    .on_change(move |watch, _, cx| {
                        let args = FolderArgs {
                            path: path.clone(),
                            watch,
                        };
                        page.update(cx, |this, cx| {
                            let call = client::call(
                                bridge::ADE_TASK_SERVICE_SET_FOLDER_WATCH,
                                (args,),
                                cx,
                            );
                            this.write(call.wait(), |_, _, _| {}, cx);
                        })
                        .ok();
                    })
                };
                let hide = {
                    let (page, path, hidden) =
                        (cx.weak_entity(), folder.path.clone(), !folder.hidden);
                    let tip = if folder.hidden {
                        common::ACTION_SHOW_ALL_LABEL
                    } else {
                        space::ADE_REPOS_FOLDER_HIDE_ALL_LABEL
                    };
                    let label = t(cx, tip, &[]);
                    action_button("ade-repos-folder-hide")
                        .label(label.clone())
                        .tooltip(tooltip_card(label))
                        .icon(if folder.hidden { "eye" } else { "eye-closed" })
                        .variant(ButtonVariant::Toolbar)
                        .pressed(folder.hidden)
                        .on_press(move |_, cx| {
                            let args = FolderHiddenArgs {
                                path: path.clone(),
                                hidden,
                            };
                            page.update(cx, |this, cx| {
                                let call = client::call(
                                    bridge::ADE_TASK_SERVICE_SET_FOLDER_HIDDEN,
                                    (args,),
                                    cx,
                                );
                                this.write(call.wait(), |_, _, _| {}, cx);
                            })
                            .ok();
                        })
                };
                let remove = {
                    let (page, path) = (cx.weak_entity(), folder.path.clone());
                    let label = t(cx, space::ADE_REPOS_FOLDER_REMOVE_TOOLTIP, &[]);
                    action_button("ade-repos-folder-remove")
                        .label(label.clone())
                        .tooltip(tooltip_card(label))
                        .icon("close")
                        .variant(ButtonVariant::Toolbar)
                        .on_press(move |_, cx| {
                            let args = PathArgs { path: path.clone() };
                            page.update(cx, |this, cx| {
                                let call = client::call(
                                    bridge::ADE_TASK_SERVICE_REMOVE_FOLDER,
                                    (args,),
                                    cx,
                                );
                                this.write(call.wait(), |(), _, _| {}, cx);
                            })
                            .ok();
                        })
                };
                let row = div()
                    .flex()
                    .items_center()
                    .gap_by(Space::S2)
                    .child(
                        div().flex_1().min_w_0().truncate().child(
                            mark(
                                "ade-repos-folder-path",
                                div().child(text(SharedString::from(folder.path.clone()))),
                            )
                            .font_data(),
                        ),
                    )
                    .child(mark(
                        "ade-repos-folder-count",
                        div()
                            .text_color(colours::FG_MUTED.hsla())
                            .child(text(count)),
                    ))
                    .child(watch)
                    .child(hide)
                    .child(remove);
                div()
                    .id(("ade-repos-folder", at))
                    .child(mark("ade-repos-folder", row).data("path", folder.path.clone()))
                    .into_any_element()
            })
            .collect();
        body.children(rows)
    }
}

impl Render for ReposPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.tab {
            Tab::Repos => self
                .current(cx)
                .map_or_else(|| t(cx, common::MODULE_REPOSITORIES_LABEL, &[]), |r| r.name),
            Tab::Folders => t(cx, space::ADE_REPOS_SCAN_FOLDERS_LABEL, &[]),
            Tab::Files => t(cx, space::REPO_SETTINGS_FILE_OTHER_FILES_LABEL, &[]),
        };
        let error = self.action.error().map(|e| e.to_owned()).or_else(|| {
            let queries = self.queries.as_ref()?;
            queries.repos.state(cx).error.map(|e| e.to_string())
        });
        let error = error.map(|error| {
            mark(
                "ade-repos-error",
                div().text_color(colours::ERROR.hsla()).child(text(error)),
            )
        });
        let (testid, content) = match self.tab {
            Tab::Repos => ("ade-repos-detail", self.repo_body(window, cx)),
            Tab::Files => ("ade-repos-files", self.files_body(window, cx)),
            Tab::Folders => ("ade-repos-folders", self.folders_body(cx)),
        };
        // A refused save shows below the fold: bring it up once.
        let failed = self.editor.as_ref().is_some_and(|(_, e)| (e.failed)(cx));
        if failed && !self.save_failed {
            self.scroll.scroll_to_bottom();
        }
        self.save_failed = failed;
        let body = div()
            .id("ade-repos-scroll")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pad(Space::S4)
            .flex()
            .flex_col()
            .gap_by(Space::S3)
            .children(error)
            .child(mark(testid, content));
        let scroll = mark("ade-repos-scroll", body.thumbs_of(&self.scroll)).scroll(&self.scroll);
        let section = div()
            .flex_1()
            .min_w_0()
            .child(panel("ade-repos-section", title).body(scroll));
        mark(
            "ade-repos",
            div()
                .flex()
                .size_full()
                .gap_by(Space::S1)
                .child(self.nav(cx))
                .child(section),
        )
    }
}
