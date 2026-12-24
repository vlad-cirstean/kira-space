//! The Review tab of the Git panel: one branch of a repository read against its base.

use std::collections::HashMap;

use gpui::{
    AnyElement, App, AppContext as _, BorrowAppContext as _, Context, Entity, Global,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::commands::{Commands, Registration};
use kira_core::shortcuts::{Scope, ShortcutId};
use kira_core::tabs::store::TabsStore;
use kira_core::text::{t, toggle_items};
use kira_core::work::review_pane::FileOrigin;
use kira_git_state::host::Host;
use kira_git_state::review::{Pane, Phase, Review};
use kira_git_state::review_comments::{self, ReviewComments};
use kira_git_state::review_files::{self, ReviewFiles};
use kira_git_state::session::{GitSession, GitSessions, Opening};
use kira_git_state::view_state::FileListMode;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::controls::{
    ButtonSize, ButtonVariant, InlineKind, action_button, empty_state, inline_state,
};
use kira_ui::forms::{search_field, sync_placeholder, toggle_group};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::picker::{ComboboxLabels, PickerOption, branch_picker, picker_popover};
use kira_ui::tokens::{colours, lengths};
use kira_wire::Json;
use kira_wire::gitreview::Reason;

use crate::review_comments_pane;
use crate::review_commits::Commits;
use crate::review_files_pane::FilesPane;
use crate::review_working::Working;

/// Branches asked to be reviewed, by window and code repository, until the panel takes them.
#[derive(Default)]
pub(crate) struct ReviewRequests(HashMap<(String, String), String>);

impl Global for ReviewRequests {}

impl ReviewRequests {
    pub(crate) fn ask(window_key: &str, code_repo_id: &str, branch: String, cx: &mut App) {
        let key = (window_key.to_owned(), code_repo_id.to_owned());
        cx.default_global::<Self>();
        cx.update_global(|all: &mut Self, _| all.0.insert(key, branch));
    }

    /// One waiting request of the window.
    pub(crate) fn take(window_key: &str, cx: &mut App) -> Option<(String, String)> {
        let key = cx
            .try_global::<Self>()?
            .0
            .keys()
            .find(|(window, _)| window == window_key)?
            .clone();
        let branch = cx.global_mut::<Self>().0.remove(&key)?;
        Some((key.1, branch))
    }
}

/// What a view of another slice's window compares: it cannot be changed there.
pub(crate) struct Lock {
    pub(crate) branch: String,
    pub(crate) base: Option<String>,
}

/// The window and repository a review view is made for.
pub(crate) struct Place<'a> {
    pub(crate) window_key: &'a str,
    pub(crate) code_repo_id: &'a str,
    /// The host's git id of the repository, empty when it knows none yet.
    pub(crate) known_repo_id: &'a str,
    pub(crate) root: &'a str,
}

pub(crate) struct ReviewView {
    pub(crate) session: Entity<GitSession>,
    pub(crate) review: Entity<Review>,
    pub(crate) files: Entity<ReviewFiles>,
    pub(crate) comments: Entity<ReviewComments>,
    pub(crate) tabs: Entity<TabsStore>,
    pub(crate) code_repo_id: String,
    /// The host's git id of the repository, which the sidebar needs no open to know.
    known_repo_id: String,
    pub(crate) list_mode: FileListMode,
    pub(crate) filter: Entity<InputState>,
    filter_shown: bool,
    pub(crate) commits: Commits,
    pub(crate) files_pane: FilesPane,
    /// The last branch asked for before the repository was open.
    waiting: Option<String>,
    resumed: bool,
    saved: Option<Json>,
    locked: bool,
    /// The locked target until the repository is open.
    lock: Option<Lock>,
    pub(crate) working: Working,
    step_chords: Vec<Registration>,
    /// The committed file last seen selected, which moves the cursor when another is.
    seen: Option<String>,
    _subscriptions: Vec<Subscription>,
}

impl ReviewView {
    pub(crate) fn new(
        place: Place<'_>,
        tabs: Entity<TabsStore>,
        lock: Option<Lock>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let Place {
            window_key,
            code_repo_id,
            known_repo_id,
            root,
        } = place;
        let session = GitSessions::of(window_key, code_repo_id, root, cx);
        let git_window = session.read(cx).window().clone();
        let review = cx.new(|cx| Review::new(git_window.clone(), lock.is_some(), cx));
        let files = cx.new(|cx| ReviewFiles::new(git_window.clone(), cx));
        let comments = cx.new(|cx| ReviewComments::new(git_window, cx));
        let placeholder = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let refs = session.read(cx).refs.clone();
        let subscriptions = vec![
            cx.observe(&session, |this: &mut Self, _, cx| this.opened(cx)),
            cx.observe(&refs, |_, _, cx| cx.notify()),
            cx.observe(&review, |this: &mut Self, _, cx| this.reviewed(cx)),
            cx.observe(&files, |this: &mut Self, _, cx| this.listed(cx)),
            cx.observe(&comments, |_, _, cx| cx.notify()),
            cx.subscribe(&files, |this, _, open, cx| {
                if let Some(host) = this.host(cx) {
                    host.open_range_diff(open, cx);
                }
            }),
            cx.subscribe(&filter, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.listed(cx);
                    this.save(cx);
                    cx.notify();
                }
            }),
        ];
        let mut this = Self {
            session,
            review,
            files,
            comments,
            tabs,
            code_repo_id: code_repo_id.to_owned(),
            known_repo_id: known_repo_id.to_owned(),
            list_mode: FileListMode::Tree,
            filter,
            filter_shown: false,
            commits: Commits::new(cx),
            files_pane: FilesPane::new(window, cx),
            waiting: None,
            resumed: lock.is_some(),
            saved: None,
            locked: lock.is_some(),
            lock,
            working: Working::new(window, cx),
            step_chords: Vec::new(),
            seen: None,
            _subscriptions: subscriptions,
        };
        crate::review_pane::navigate(window_key, code_repo_id, cx);
        this.opened(cx);
        this
    }

    /// Keeps the trees in line with the list, so a step or a navigator reads the order shown.
    fn listed(&mut self, cx: &mut Context<Self>) {
        self.sync_committed_tree(cx);
        let selected = self.files.read(cx).selected().map(str::to_owned);
        if selected != self.seen {
            self.seen.clone_from(&selected);
            if let Some(path) = selected {
                self.set_cursor(FileOrigin::Committed, path, cx);
            }
        }
        cx.notify();
    }

    /// The panel header's search button: the filter field of this view.
    pub(crate) fn toggle_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.filter_shown = !self.filter_shown;
        if self.filter_shown {
            self.filter.update(cx, |input, cx| input.focus(window, cx));
        }
        cx.notify();
    }

    pub(crate) fn host(&self, cx: &App) -> Option<Host> {
        let session = self.session.read(cx);
        Some(Host::new(
            session.window().clone(),
            self.tabs.clone(),
            &self.code_repo_id,
            &self.repo_id(cx)?,
        ))
    }

    /// The open reply's id, else the one the host knows once the open has answered.
    fn repo_id(&self, cx: &App) -> Option<String> {
        let session = self.session.read(cx);
        session.repo_id().map(str::to_owned).or_else(|| {
            let answered = matches!(session.opening(), Opening::Answered(_));
            (answered && !self.known_repo_id.is_empty()).then(|| self.known_repo_id.clone())
        })
    }

    /// Reviews `branch`, once the repository is open.
    pub(crate) fn request(&mut self, branch: String, cx: &mut Context<Self>) {
        self.waiting = Some(branch);
        self.opened(cx);
    }

    fn opened(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id(cx) else {
            cx.notify();
            return;
        };
        let session = self.session.read(cx);
        if session.repo_id().is_none() {
            let refs = session.refs.clone();
            refs.update(cx, |refs, cx| refs.set_repo_id(Some(repo_id), cx));
        }
        if let Some(Lock { branch, base }) = self.lock.take() {
            self.target(branch, base, Pane::Files, cx);
        } else if let Some(branch) = self.waiting.take() {
            self.resumed = true;
            self.pick_branch(branch, cx);
        } else if !self.resumed {
            self.resumed = true;
            self.resume(cx);
        }
        cx.notify();
    }

    /// The review the repository's graph tab kept.
    fn resume(&mut self, cx: &mut Context<Self>) {
        let kept = self.host(cx).and_then(|host| host.load_review_session(cx));
        let Some(kept) = kept else { return };
        let field = |name: &str| kept.get(name).and_then(Json::as_str).map(str::to_owned);
        let Some(branch) = field("branch") else {
            return;
        };
        let pane = match field("pane").as_deref() {
            Some("files") => Pane::Files,
            Some("comments") => Pane::Comments,
            _ => Pane::Commits,
        };
        if field("listMode").as_deref() == Some("flat") {
            self.list_mode = FileListMode::Flat;
        }
        self.target(branch, field("baseOverride"), pane, cx);
    }

    pub(crate) fn pick_branch(&mut self, branch: String, cx: &mut Context<Self>) {
        self.target(branch, None, Pane::Commits, cx);
    }

    fn target(&mut self, branch: String, base: Option<String>, pane: Pane, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id(cx) else {
            return;
        };
        self.commits.forget();
        self.review.update(cx, |review, cx| {
            review.set_target(repo_id, branch, base, pane, cx);
        });
    }

    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commits.forget();
        self.files_pane
            .tree
            .update(cx, |tree, cx| tree.reset(window, cx));
        self.filter_shown = false;
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.review.update(cx, Review::clear_target);
    }

    /// Brings the files and comments stores in line with what is under review.
    fn reviewed(&mut self, cx: &mut Context<Self>) {
        let review = self.review.read(cx);
        let repo_id = self.repo_id(cx);
        let branch = review.branch().map(str::to_owned);
        let base = review
            .resolution()
            .filter(|r| r.range.kind == "ready")
            .and_then(|r| r.base.clone());
        let compared =
            repo_id
                .clone()
                .zip(branch.clone())
                .zip(base)
                .map(|((repo_id, branch), base)| review_files::Target {
                    repo_id,
                    branch,
                    base,
                });
        let commented = repo_id
            .zip(branch)
            .map(|(repo_id, branch)| review_comments::Target { repo_id, branch });
        if self.commits.compared != compared {
            self.commits.compared = compared.clone();
            self.files
                .update(cx, |files, cx| files.set_target(compared, cx));
        }
        if self.commits.commented != commented {
            self.commits.commented = commented.clone();
            self.comments
                .update(cx, |comments, cx| comments.set_target(commented, cx));
        }
        self.save(cx);
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let review = self.review.read(cx);
        if self.locked {
            return;
        }
        // A branch being resolved would save over the base it is resumed with.
        if matches!(review.phase(), Phase::Resolving) {
            return;
        }
        let kept = review.branch().map(|branch| {
            let resolution = review.resolution();
            let base = resolution
                .filter(|r| r.reason == Reason::OVERRIDE)
                .and_then(|r| r.base.clone());
            let pane = match review.pane() {
                Pane::Commits => "commits",
                Pane::Files => "files",
                Pane::Comments => "comments",
            };
            let mode = match self.list_mode {
                FileListMode::Tree => "tree",
                FileListMode::Flat => "flat",
            };
            serde_json::json!({
                "branch": branch,
                "baseOverride": base,
                "pane": pane,
                "listMode": mode,
                "filter": self.filter.read(cx).value().to_string(),
                "diffMode": "sinceReview",
            })
        });
        if kept != self.saved
            && let Some(host) = self.host(cx)
        {
            self.saved.clone_from(&kept);
            host.save_review_session(kept, cx);
        }
    }

    fn branch_options(&self, cx: &App) -> Vec<PickerOption> {
        let listed = self.session.read(cx).refs.read(cx).listed().clone();
        let current = self.session.read(cx).refs.read(cx).current_branch_name();
        let local = listed.branches.iter().map(|r| (r, "local"));
        let remote = listed.remote_branches.iter().map(|r| (r, "remote"));
        local
            .chain(remote)
            .map(|(r, group)| {
                PickerOption::new(r.short_name.clone(), r.short_name.clone())
                    .group(group)
                    .current(current == Some(r.short_name.as_str()))
            })
            .collect()
    }

    fn picker(
        &self,
        testid: &'static str,
        on_pick: impl Fn(&mut Self, String, &mut Context<Self>) + Clone + 'static,
        cx: &mut Context<Self>,
    ) -> impl Fn(&mut Window, &mut App) -> AnyElement + 'static {
        let options = std::rc::Rc::new(self.branch_options(cx));
        let local = t(cx, common::MODULE_BRANCHES_LABEL, &[]);
        let remote = t(cx, git::PICKER_REMOTE_BRANCHES_LABEL, &[]);
        let search = t(cx, common::PICKER_FIND_BRANCH_PLACEHOLDER, &[]);
        let labels = ComboboxLabels::new(
            t(cx, common::ACTION_SHOW_MORE_LABEL, &[]),
            t(cx, common::PICKER_CURRENT_LABEL, &[]),
        );
        let empty = t(cx, common::PICKER_NO_BRANCHES_EMPTY, &[]);
        let this = cx.weak_entity();
        move |_, _| {
            let (this, on_pick) = (this.clone(), on_pick.clone());
            branch_picker(
                testid,
                options.clone(),
                local.clone(),
                remote.clone(),
                labels.clone(),
            )
            .placeholder(search.clone())
            .empty(empty.clone())
            .on_select(move |value, _, cx| {
                let value = value.to_owned();
                this.update(cx, |this, cx| on_pick(this, value, cx)).ok();
            })
            .into_any_element()
        }
    }

    fn header(&mut self, cx: &mut Context<Self>) -> gpui::Div {
        let review = self.review.read(cx);
        let branch: SharedString = review.branch().unwrap_or_default().to_owned().into();
        let resolution = review.resolution().cloned();
        let listing = *review.phase() == Phase::Listing;
        let base = resolution.as_ref().and_then(|r| r.base.clone());
        let mut row = if self.locked {
            bar()
                .child(icon("git-branch"))
                .child(branch_name(branch))
                .child(icon("arrow-swap"))
                .child(mark(
                    "review-base-name",
                    div()
                        .min_w_0()
                        .truncate()
                        .child(text(base.unwrap_or_default())),
                ))
        } else {
            self.sides(branch, base, cx)
        };
        if let Some(resolution) = resolution.filter(|r| listing && r.range.kind == "ready") {
            let commits = t(
                cx,
                git::REVIEW_COMMITS_COUNT_LABEL,
                &[(
                    "count",
                    Arg::Count(resolution.range.commit_count.unwrap_or(0)),
                )],
            );
            let files = t(
                cx,
                git::REVIEW_FILES_CHANGED_LABEL,
                &[(
                    "count",
                    Arg::Count(self.files.read(cx).files().len() as i64),
                )],
            );
            let summary = t(
                cx,
                common::DOT_PAIR_LABEL,
                &[("first", commits.into()), ("second", files.into())],
            );
            row = row.child(
                div()
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(summary)),
            );
        }
        row
    }

    /// The bar's start while both sides can be changed: back, the base picker and the swap.
    fn sides(
        &mut self,
        branch: SharedString,
        base: Option<String>,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let back = cx.listener(|this, (): &(), window, cx| this.back(window, cx));
        let swap = cx.listener(|this, (): &(), _, cx| {
            this.commits.forget();
            this.review.update(cx, Review::swap_base_and_branch);
        });
        let label = base.unwrap_or_else(|| t(cx, git::REVIEW_BASE_CHOOSE_LABEL, &[]));
        let body = self.picker(
            "base-selector",
            |this, base, cx| {
                this.commits.forget();
                this.review
                    .update(cx, |review, cx| review.set_base(base, cx));
            },
            cx,
        );
        bar()
            .child(
                action_button("review-back-button")
                    .size(ButtonSize::IconSm)
                    .icon("arrow-left")
                    .name(t(cx, git::REVIEW_BACK_TOOLTIP, &[]))
                    .on_press(move |window, cx| back(&(), window, cx)),
            )
            .child(branch_name(branch))
            .child(picker_popover(
                "base-selector",
                label,
                move |_, window, cx| body(window, cx),
            ))
            .child(
                action_button("review-swap-button")
                    .size(ButtonSize::IconSm)
                    .icon("arrow-swap")
                    .name(t(cx, git::REVIEW_SWAP_TOOLTIP, &[]))
                    .on_press(move |window, cx| swap(&(), window, cx)),
            )
    }

    /// No commits, only uncommitted files: no Commits pane, the rest stays.
    fn working_only(&self, cx: &App) -> bool {
        *self.review.read(cx).phase() == Phase::Empty && self.working.count() > 0
    }

    fn shown_pane(&self, cx: &App) -> Pane {
        match self.review.read(cx).pane() {
            Pane::Commits if self.working_only(cx) => Pane::Files,
            pane => pane,
        }
    }

    fn toolbar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let working_only = self.working_only(cx);
        let active = self.shown_pane(cx);
        let review = self.review.read(cx);
        let commits = review
            .resolution()
            .and_then(|r| r.range.commit_count)
            .unwrap_or(0);
        let panes = [
            (
                Pane::Commits,
                "review-pane-commits",
                common::MODULE_COMMITS_LABEL,
                "git-commit",
                commits,
            ),
            (
                Pane::Files,
                "review-pane-files",
                common::MODULE_FILES_LABEL,
                "files",
                self.files.read(cx).files().len() as i64,
            ),
            (
                Pane::Comments,
                "review-pane-comments",
                git::REVIEW_PANE_COMMENTS_LABEL,
                "comment",
                self.comments.read(cx).comments().len() as i64,
            ),
        ];
        let mut row = bar();
        for (pane, testid, label, glyph, count) in panes {
            if working_only && pane == Pane::Commits {
                continue;
            }
            let press = cx.listener(move |this, (): &(), _, cx| {
                this.review
                    .update(cx, |review, cx| review.set_pane(pane, cx));
            });
            row = row.child(
                action_button(testid)
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon(glyph)
                    .label(count.to_string())
                    .name(t(cx, label, &[]))
                    .pressed(active == pane)
                    .on_press(move |window, cx| press(&(), window, cx)),
            );
        }
        let toggle = cx.listener(|this, (): &(), window, cx| this.toggle_filter(window, cx));
        let typed = !self.filter.read(cx).value().is_empty();
        let filter_label = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        row = row.child(div().flex_1()).child(
            action_button("review-filter-toggle")
                .size(ButtonSize::IconSm)
                .icon("search")
                .name(filter_label.clone())
                .pressed(self.filter_shown || typed)
                .on_press(move |window, cx| toggle(&(), window, cx)),
        );
        let mut items = toggle_items(
            &[
                ("tree", git::FILE_TREE_LIST_TREE_TOOLTIP),
                ("flat", git::FILE_TREE_LIST_FLAT_TOOLTIP),
            ],
            cx,
        );
        for (item, name) in items.iter_mut().zip(["list-tree", "list-flat"]) {
            item.icon = Some(name.into());
        }
        let selected = SharedString::from(match self.list_mode {
            FileListMode::Tree => "tree",
            FileListMode::Flat => "flat",
        });
        let weak = cx.weak_entity();
        row = row.child(
            toggle_group("review-list-mode", items, vec![selected]).on_change(
                move |values, _, cx| {
                    let mode = if values.iter().any(|v| v == "flat") {
                        FileListMode::Flat
                    } else {
                        FileListMode::Tree
                    };
                    weak.update(cx, |this, cx| {
                        this.list_mode = mode;
                        this.save(cx);
                        cx.notify();
                    })
                    .ok();
                },
            ),
        );
        let field = self.filter_shown.then(|| {
            div()
                .px(px(lengths::S_2))
                .pb(px(lengths::S_2))
                .child(search_field(
                    "review-file-filter",
                    &self.filter,
                    filter_label,
                    t(cx, common::ACTION_CLEAR_LABEL, &[]),
                ))
        });
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(mark("review-toolbar", row))
            .children(field)
            .into_any_element()
    }

    fn no_branch(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let body = self.picker(
            "review-branch",
            |this, branch, cx| this.pick_branch(branch, cx),
            cx,
        );
        let column = div()
            .id("review-no-branch")
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .gap(px(lengths::S_2))
            .p(px(lengths::S_4))
            .child(text(t(cx, git::REVIEW_START_TITLE, &[])))
            .child(div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                cx,
                git::REVIEW_NO_BRANCH_EMPTY_HINT,
                &[],
            ))))
            .child(div().flex_1().min_h_0().child(PickerBody(Box::new(body))));
        mark("review-no-branch", column).into_any_element()
    }

    /// What stands in place of the panes while there is nothing to list.
    fn phase_note(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = self.review.read(cx);
        let branch = review.branch().unwrap_or_default().to_owned();
        let base = review
            .resolution()
            .and_then(|r| r.base.clone())
            .unwrap_or_default();
        let params = [
            ("branch", Arg::from(branch.as_str())),
            ("base", Arg::from(base.as_str())),
        ];
        let (kind, message) = match review.phase() {
            Phase::Resolving => (
                InlineKind::Loading,
                t(cx, git::REVIEW_RESOLVING_LOADING, &[]),
            ),
            Phase::Ask => (InlineKind::Empty, t(cx, git::REVIEW_ASK_BODY, &params)),
            Phase::Unrelated => (
                InlineKind::Empty,
                t(cx, git::REVIEW_UNRELATED_BODY, &params),
            ),
            Phase::Empty if self.working.count() == 0 => {
                (InlineKind::Empty, t(cx, git::REVIEW_EMPTY_BODY, &params))
            }
            Phase::Error(error) => (
                InlineKind::Error,
                t(
                    cx,
                    git::REVIEW_PHASE_ERROR_ERROR,
                    &[
                        ("branch", Arg::from(branch.as_str())),
                        ("error", Arg::from(error.as_str())),
                    ],
                ),
            ),
            Phase::Idle | Phase::Listing | Phase::Empty => return None,
        };
        Some(inline_state(kind).child(text(message)).into_any_element())
    }
}

fn branch_name(branch: SharedString) -> impl IntoElement {
    mark(
        "review-branch-name",
        div().min_w_0().truncate().child(text(branch)),
    )
}

/// The height of one line of the panel's bars.
fn bar() -> gpui::Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(lengths::S_2))
        .px(px(lengths::S_2))
        .py(px(lengths::S_2))
}

type Draw = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
struct PickerBody(Draw);

impl gpui::RenderOnce for PickerBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

impl Render for ReviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let placeholder = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        sync_placeholder(&self.filter, placeholder.into(), window, cx);
        let root = div()
            .id("repo-review-host")
            .role(Role::Group)
            .flex()
            .flex_col()
            .size_full()
            .min_h_0();
        let failed = match self.session.read(cx).opening() {
            kira_git_state::session::Opening::Failed(error) => Some(error.to_string()),
            _ => None,
        };
        if let Some(error) = failed {
            let state = empty_state(t(cx, common::STATE_LOAD_FAILED_TITLE, &[]))
                .description(error)
                .fill(true);
            return mark("repo-review-host", root.child(state));
        }
        if self.review.read(cx).branch().is_none() {
            let body = self.no_branch(cx);
            return mark("repo-review-host", root.child(body));
        }
        let panes = *self.review.read(cx).phase() == Phase::Listing || self.working_only(cx);
        // The step chords are the locked window's; a hidden view holds none.
        self.step_chords = match self.locked && panes {
            true => [
                (ShortcutId::ReviewNextUnreviewed, true),
                (ShortcutId::ReviewPreviousUnreviewed, false),
            ]
            .map(|(id, forward)| {
                let this = cx.weak_entity();
                let step = move |_: &mut Window, cx: &mut App| {
                    this.update(cx, |this, cx| this.step(forward, cx)).ok();
                };
                Commands::register(window, id, step, cx)
            })
            .into(),
            false => Vec::new(),
        };
        let root = root.when(self.locked, |el| {
            el.key_context(Scope::View.key_context().unwrap_or_default())
        });
        let mut root = root.child(self.header(cx));
        if let Some(note) = self.phase_note(cx) {
            root = root.child(note);
        }
        if panes {
            let pane = self.shown_pane(cx);
            root = root.child(self.toolbar(cx));
            let body = match pane {
                Pane::Commits => self.commit_list(window, cx),
                Pane::Files => self.files_body(cx),
                Pane::Comments => review_comments_pane::render(self, cx),
            };
            root = root.child(div().flex().flex_col().flex_1().min_h_0().child(body));
        }
        mark("repo-review-host", root)
    }
}
