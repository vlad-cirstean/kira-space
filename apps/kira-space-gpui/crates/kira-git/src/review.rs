//! The Review tab of the Git panel: one branch of a repository read against its base.

use gpui_component::v_flex;
use kira_core::repos::CodeRepos;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_query::error::error_text;
use kira_ui::controls::clipped;
use kira_ui::controls::empty_state;
use kira_ui::controls::muted;
use kira_ui::controls::subtle;
use kira_ui::panel::{Toolbar, toolbar};
use kira_ui::scale::IconSize;
use kira_ui::scale::Space;
use kira_ui::style::{KiraStyle as _, TextSize, Truncate};
use kira_ui::tokens::colours;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, AppContext as _, BorrowAppContext as _, Context, Div, Entity, Global,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
    prelude::FluentBuilder as _,
};
use gpui_component::input::{InputEvent, InputState};
use kira_core::announce::announce;
use kira_core::commands::{Commands, Registration};
use kira_core::shortcuts::{Scope, ShortcutId};
use kira_core::tabs::store::TabsStore;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::view::panel_search::{PanelSearch, panel_search};
use kira_core::work::review_pane::FileOrigin;
use kira_git_state::host::Host;
use kira_git_state::review::{Pane, Phase, Review};
use kira_git_state::review_comments::{self, ReviewComments};
use kira_git_state::review_files::{self, DiffMode, ReviewFiles};
use kira_git_state::session::{GitSession, GitSessions, Opening};
use kira_git_state::view_state::FileListMode;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_review::changed::list_mode_toggle;
use kira_ui::controls::{ButtonSize, InlineKind, action_button, inline_state};
use kira_ui::forms::{
    InputSize, ToggleItem, ToggleSize, search_field, single_pick, sync_placeholder,
};
use kira_ui::icon::icon;
use kira_ui::mark::{mark, text};
use kira_ui::picker::{Combobox, PickerGroup, PickerOption, branch_popover};
use kira_ui::sr_only;
use kira_wire::Json;
use kira_wire::gitreview::Reason;

use crate::dialogs::branch_choices;
use crate::review_comments_pane;
use crate::review_commits::Commits;
use crate::review_files_pane::{FilesPane, branch_and_base};
use crate::review_working::Working;

/// Typing pauses this long before the lists filter.
const FILTER_PAUSE: Duration = Duration::from_millis(150);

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
    /// The records the view head reads; the locked window shows no head.
    pub(crate) repos: Option<Entity<CodeRepos>>,
}

pub(crate) struct ReviewView {
    pub(crate) session: Entity<GitSession>,
    pub(crate) review: Entity<Review>,
    pub(crate) files: Entity<ReviewFiles>,
    pub(crate) comments: Entity<ReviewComments>,
    pub(crate) tabs: Entity<TabsStore>,
    pub(crate) code_repo_id: String,
    repos: Option<Entity<CodeRepos>>,
    /// The host's git id of the repository, which the sidebar needs no open to know.
    known_repo_id: String,
    pub(crate) list_mode: FileListMode,
    pub(crate) filter: Entity<InputState>,
    /// The text the lists are filtered by: the field's, once typing pauses.
    pub(crate) list_filter: String,
    filter_pause: Debounce<Self>,
    filter_shown: bool,
    /// A resumed filter still to be put in the field.
    kept_filter: Option<String>,
    pub(crate) commits: Commits,
    pub(crate) files_pane: FilesPane,
    /// The last branch asked for before the repository was open.
    waiting: Option<String>,
    resumed: bool,
    saved: Option<Json>,
    pub(crate) locked: bool,
    /// The locked target until the repository is open.
    lock: Option<Lock>,
    pub(crate) working: Working,
    /// Whether the resolved comments are unfolded.
    pub(crate) resolved_open: bool,
    step_chords: Vec<Registration>,
    /// The phase last announced, and the words a screen reader heard for it.
    heard: Option<Phase>,
    live: String,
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
            repos,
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
                    this.filter_pause.call(cx, Self::apply_filter);
                    this.save(cx);
                    cx.notify();
                }
            }),
        ];
        let mut subscriptions = subscriptions;
        if let Some(repos) = &repos {
            subscriptions.push(cx.observe(repos, |_, _, cx| cx.notify()));
        }
        let mut this = Self {
            repos,
            session,
            review,
            files,
            comments,
            tabs,
            code_repo_id: code_repo_id.to_owned(),
            known_repo_id: known_repo_id.to_owned(),
            list_mode: FileListMode::Tree,
            filter,
            list_filter: String::new(),
            filter_pause: Debounce::new(FILTER_PAUSE),
            filter_shown: false,
            kept_filter: None,
            commits: Commits::new(),
            files_pane: FilesPane::new(window, cx),
            waiting: None,
            resumed: lock.is_some(),
            saved: None,
            locked: lock.is_some(),
            lock,
            working: Working::new(window, cx),
            resolved_open: false,
            step_chords: Vec::new(),
            heard: None,
            live: String::new(),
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

    fn apply_filter(&mut self, cx: &mut Context<Self>) {
        self.list_filter = self.filter.read(cx).value().to_string();
        self.listed(cx);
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
        let repo_id = self.repo_id(cx)?;
        let session = self.session.read(cx);
        Some(session.host(self.tabs.clone(), &self.code_repo_id, &repo_id))
    }

    /// The open reply's id, else the one the host knows once the open has answered.
    fn repo_id(&self, cx: &App) -> Option<String> {
        let session = self.session.read(cx);
        session.repo_id().map(str::to_owned).or_else(|| {
            // A locked view works by the host's id even when the open failed, as the web does.
            let settled = match session.opening() {
                Opening::Answered(_) => true,
                Opening::Failed(_) => self.locked,
                Opening::Running => false,
            };
            (settled && !self.known_repo_id.is_empty()).then(|| self.known_repo_id.clone())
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
        if field("diffMode").as_deref() == Some("range") {
            self.files
                .update(cx, |files, cx| files.set_mode(DiffMode::Full, cx));
        }
        // Setting the field needs a window; the next draw has one.
        self.kept_filter = field("filter").filter(|f| !f.is_empty());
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
        self.files_pane.tree.update(cx, |tree, cx| tree.reset(cx));
        self.filter_shown = false;
        self.filter
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.list_filter.clear();
        self.review.update(cx, Review::clear_target);
    }

    /// One announcement per phase entered, so a screen reader hears "nothing to review".
    fn announce_phase(&mut self, cx: &mut Context<Self>) {
        let review = self.review.read(cx);
        let phase = review.phase().clone();
        if self.heard.as_ref() == Some(&phase) {
            return;
        }
        let branch = review.branch().unwrap_or_default().to_owned();
        let resolution = review.resolution();
        let base = resolution.and_then(|r| r.base.clone()).unwrap_or_default();
        let count = resolution
            .filter(|r| r.range.kind == "ready")
            .and_then(|r| r.range.commit_count);
        let (message, error) = match &phase {
            Phase::Ask => (Some(git::REVIEW_PHASE_ASK_ANNOUNCE), String::new()),
            Phase::Unrelated => (Some(git::REVIEW_PHASE_UNRELATED_ANNOUNCE), String::new()),
            Phase::Empty => (Some(git::REVIEW_PHASE_EMPTY_ANNOUNCE), String::new()),
            Phase::Listing => (Some(git::REVIEW_PHASE_LISTING_ANNOUNCE), String::new()),
            Phase::Error(error) => (Some(git::REVIEW_PHASE_ERROR_ERROR), error.clone()),
            Phase::Idle | Phase::Resolving => (None, String::new()),
        };
        self.heard = Some(phase);
        let Some(message) = message else {
            return;
        };
        let summary = count.map_or_else(String::new, |count| {
            let args = [("count", Arg::Count(count))];
            t(cx, git::REVIEW_COMMITS_COUNT_LABEL, &args)
        });
        let args = [
            ("branch", Arg::from(branch.as_str())),
            ("base", Arg::from(base.as_str())),
            ("summary", Arg::from(summary.as_str())),
            ("error", Arg::from(error.as_str())),
        ];
        self.live = t(cx, message, &args);
        announce(self.live.clone(), cx);
    }

    /// Brings the files and comments stores in line with what is under review.
    fn reviewed(&mut self, cx: &mut Context<Self>) {
        self.announce_phase(cx);
        // Every change of the commits or their expansion comes through here.
        self.commits.rows = None;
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

    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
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
                "filter": self.kept_filter.clone()
                    .unwrap_or_else(|| self.filter.read(cx).value().to_string()),
                "diffMode": match self.files.read(cx).mode() {
                    DiffMode::SinceReview => "sinceReview",
                    DiffMode::Full => "range",
                },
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
        let picker = branch_choices(std::rc::Rc::new(self.branch_options(cx)), cx);
        let this = cx.weak_entity();
        move |_, _| {
            let (this, on_pick) = (this.clone(), on_pick.clone());
            picker(testid)
                .on_select(move |value, _, cx| {
                    let value = value.to_owned();
                    this.update(cx, |this, cx| on_pick(this, value, cx)).ok();
                })
                .into_any_element()
        }
    }

    /// The base's choices: the ones the host suggests, then every branch.
    fn base_picker(
        &self,
        cx: &mut Context<Self>,
    ) -> impl Fn(&mut Window, &mut App) -> Combobox + 'static {
        let resolution = self.review.read(cx).resolution();
        let current = resolution.and_then(|r| r.base.clone());
        let mut options: Vec<PickerOption> = resolution
            .map(|r| r.candidates.as_slice())
            .unwrap_or_default()
            .iter()
            .filter(|c| current.as_ref() != Some(&c.r#ref))
            .map(|c| {
                let value = format!("{SUGGESTED_PREFIX}{}", c.r#ref);
                let option = PickerOption::new(value, c.r#ref.clone()).group("suggested");
                match reason_label(&c.reason) {
                    Some(message) => option.detail(t(cx, message, &[])),
                    None => option,
                }
            })
            .collect();
        options.extend(self.branch_options(cx));
        let groups: Vec<PickerGroup> = [
            ("suggested", git::REVIEW_BASE_SUGGESTED_LABEL),
            ("local", common::MODULE_BRANCHES_LABEL),
            ("remote", git::PICKER_REMOTE_BRANCHES_LABEL),
        ]
        .into_iter()
        .map(|(id, label)| PickerGroup {
            id: id.into(),
            label: t(cx, label, &[]).into(),
        })
        .collect();
        let picker = branch_choices(std::rc::Rc::new(options), cx);
        let this = cx.weak_entity();
        move |_, _| {
            let this = this.clone();
            picker("base-selector")
                .groups(groups.clone())
                .on_select(move |value, _, cx| {
                    let base = value.strip_prefix(SUGGESTED_PREFIX).unwrap_or(value);
                    let base = base.to_owned();
                    this.update(cx, |this, cx| {
                        this.commits.forget();
                        this.review
                            .update(cx, |review, cx| review.set_base(base, cx));
                    })
                    .ok();
                })
        }
    }

    fn header(&mut self, cx: &mut Context<Self>) -> Toolbar {
        let review = self.review.read(cx);
        let branch: SharedString = review.branch().unwrap_or_default().to_owned().into();
        let resolution = review.resolution().cloned();
        let listing = *review.phase() == Phase::Listing;
        let base = resolution.as_ref().and_then(|r| r.base.clone());
        let mut row = if self.locked {
            toolbar()
                .child(head_icon("git-branch"))
                .child(branch_name(branch))
                .child(head_icon("arrow-swap"))
                .child(mark("review-base-name", ref_name(base.unwrap_or_default())))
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
                subtle(summary)
                    .text_scale(TextSize::Sm)
                    .ml_auto()
                    .truncated(Truncate::End),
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
    ) -> Toolbar {
        let back = cx.listener(|this, (): &(), window, cx| this.back(window, cx));
        let swap = cx.listener(|this, (): &(), _, cx| {
            this.commits.forget();
            this.review.update(cx, Review::swap_base_and_branch);
        });
        let label = base.unwrap_or_else(|| t(cx, git::REVIEW_BASE_CHOOSE_LABEL, &[]));
        let body = self.base_picker(cx);
        let reason = self
            .review
            .read(cx)
            .resolution()
            .filter(|r| r.base.is_some())
            .and_then(|r| reason_label(&r.reason))
            .map(|message| t(cx, message, &[]));
        let mut trigger = branch_popover("base-selector", label, body).size(InputSize::Kira);
        if let Some(reason) = reason {
            trigger = trigger.detail(reason);
        }
        toolbar()
            .child(
                action_button("review-back-button")
                    .size(ButtonSize::KiraIcon)
                    .icon("arrow-left")
                    .name(t(cx, git::REVIEW_BACK_TOOLTIP, &[]))
                    .on_press(move |window, cx| back(&(), window, cx)),
            )
            .child(branch_name(branch))
            .child(trigger)
            .child(
                action_button("review-swap-button")
                    .size(ButtonSize::KiraIcon)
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
                "commits",
                common::MODULE_COMMITS_LABEL,
                "git-commit",
                commits,
            ),
            (
                Pane::Files,
                "files",
                common::MODULE_FILES_LABEL,
                "files",
                self.files.read(cx).files().len() as i64,
            ),
            (
                Pane::Comments,
                "comments",
                git::REVIEW_PANE_COMMENTS_LABEL,
                "comment-discussion",
                self.comments.read(cx).comments().len() as i64,
            ),
        ];
        let shown = panes
            .iter()
            .filter(|(pane, ..)| !(working_only && *pane == Pane::Commits));
        let (mut items, mut counts, mut selected) = (Vec::new(), Vec::new(), "");
        for (pane, value, label, glyph, count) in shown {
            items.push(ToggleItem {
                value: (*value).into(),
                label: t(cx, *label, &[]).into(),
                icon: Some((*glyph).into()),
            });
            counts.push(Some(count.to_string().into()));
            if active == *pane {
                selected = *value;
            }
        }
        let weak = cx.weak_entity();
        let pick = move |value: SharedString, _: &mut Window, cx: &mut App| {
            let pane = match value.as_ref() {
                "commits" => Pane::Commits,
                "comments" => Pane::Comments,
                _ => Pane::Files,
            };
            weak.update(cx, |this, cx| {
                this.review
                    .update(cx, |review, cx| review.set_pane(pane, cx));
                if pane == Pane::Comments {
                    this.comments.update(cx, ReviewComments::reload);
                }
            })
            .ok();
        };
        let switch = single_pick("review-panes", items, selected, pick)
            .item_prefix("review-pane")
            .icon_only()
            .size(ToggleSize::Kira)
            .counts("review-pane-count", counts)
            .plain_counts();
        let mut row = toolbar().child(switch);
        let toggle = cx.listener(|this, (): &(), window, cx| this.toggle_filter(window, cx));
        let typed = !self.filter.read(cx).value().is_empty();
        let filter_label = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        row = row.child(
            action_button("review-filter-toggle")
                .size(ButtonSize::KiraIcon)
                .icon("search")
                .name(filter_label.clone())
                .pressed(self.filter_shown || typed)
                .on_press(move |window, cx| toggle(&(), window, cx)),
        );
        let weak = cx.weak_entity();
        row = row.child(list_mode_toggle(
            "review-list-mode",
            self.list_mode,
            move |mode, cx| {
                weak.update(cx, |this, cx| {
                    this.list_mode = mode;
                    this.listed(cx);
                    this.save(cx);
                    cx.notify();
                })
                .ok();
            },
            cx,
        ));
        let field = self.filter_shown.then(|| {
            div()
                .pad_x(Space::S2)
                .pb(Space::S2.px())
                .child(search_field(
                    "review-file-filter",
                    &self.filter,
                    filter_label,
                    t(cx, common::ACTION_CLEAR_SEARCH_LABEL, &[]),
                ))
        });
        v_flex()
            .flex_none()
            .child(row.testid("review-toolbar"))
            .children(field)
            .into_any_element()
    }

    fn no_branch(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let body = self.picker(
            "review-branch",
            |this, branch, cx| this.pick_branch(branch, cx),
            cx,
        );
        let column = kira_ui::column(Space::S2)
            .id("review-no-branch")
            .size_full()
            .min_h_0()
            .pad(Space::S4)
            .child(text(t(cx, git::REVIEW_START_TITLE, &[])))
            .child(muted(t(cx, git::REVIEW_NO_BRANCH_EMPTY_HINT, &[])))
            .child(div().flex_1().min_h_0().child(PickerBody(Box::new(body))));
        mark("review-no-branch", column).into_any_element()
    }

    /// What stands in place of the panes while there is nothing to list.
    fn phase_note(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let review = self.review.read(cx);
        let branch = review.branch().unwrap_or_default().to_owned();
        let params = branch_and_base(review);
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
        let phase = review.phase().clone();
        let state = inline_state(kind).child(text(message.clone()));
        Some(match phase {
            Phase::Empty => mark("review-empty", div().child(state)).into_any_element(),
            Phase::Error(_) => {
                let retry = cx.listener(|this, (): &(), _, cx| {
                    this.commits.forget();
                    this.review.update(cx, Review::retry);
                });
                let failed = QueryState::Failed {
                    message: message.into(),
                    retry: Some(Rc::new(move |window: &mut Window, cx: &mut App| {
                        retry(&(), window, cx);
                    })),
                };
                let state = query_state(QueryVariant::Pane, failed, cx)
                    .retry_testid("review-retry")
                    .element();
                div().flex_1().min_h_0().child(state).into_any_element()
            }
            _ => state.into_any_element(),
        })
    }
}

/// Keeps a suggested base's value apart from the same ref in the branch list.
const SUGGESTED_PREFIX: &str = "s:";

/// Why the host picked a base; nothing for one the user picked.
fn reason_label(reason: &Reason) -> Option<Message> {
    if *reason == Reason::UPSTREAM {
        Some(git::REVIEW_BASE_REASON_UPSTREAM_LABEL)
    } else if *reason == Reason::DEFAULT_BRANCH {
        Some(git::REVIEW_BASE_REASON_DEFAULT_BRANCH_LABEL)
    } else {
        None
    }
}

fn branch_name(branch: SharedString) -> impl IntoElement {
    mark("review-branch-name", ref_name(branch))
}

/// A ref in the head: the data font, cut when the row is short.
fn ref_name(name: impl Into<SharedString>) -> Div {
    clipped(name.into()).font_data().text_scale(TextSize::Md)
}

/// A head glyph, at the web's edge and ink.
fn head_icon(name: &'static str) -> impl IntoElement {
    icon(name).sized(IconSize::Sm).ink(colours::FG_MUTED.hsla())
}

type Draw = Box<dyn Fn(&mut Window, &mut App) -> AnyElement>;

#[derive(IntoElement)]
struct PickerBody(Draw);

impl gpui::RenderOnce for PickerBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        (self.0)(window, cx)
    }
}

impl PanelSearch for ReviewView {
    fn search_input(&self) -> &Entity<InputState> {
        &self.filter
    }

    fn show_field(&mut self, cx: &mut Context<Self>) -> bool {
        let review = self.review.read(cx);
        let listed = review.branch().is_some() && *review.phase() == Phase::Listing;
        if !listed && !self.working_only(cx) {
            return false;
        }
        self.filter_shown = true;
        true
    }

    fn typed(&mut self, _: &str, cx: &mut Context<Self>) {
        self.listed(cx);
        self.save(cx);
    }
}

impl Render for ReviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let placeholder = t(cx, git::FILE_TREE_FILTER_PLACEHOLDER, &[]);
        sync_placeholder(&self.filter, placeholder.into(), window, cx);
        if let Some(kept) = self.kept_filter.take() {
            self.filter
                .update(cx, |input, cx| input.set_value(kept, window, cx));
            self.apply_filter(cx);
        }
        // The locked window is no side panel: it keeps the view's key scope.
        let base = if self.locked {
            div()
        } else {
            panel_search(div(), cx)
        };
        let root = base
            .id("repo-review-host")
            .role(Role::Group)
            .flex()
            .flex_col()
            .size_full()
            .min_h_0();
        // A locked view with a known id shows the review and its own errors, as the web does.
        let needs_open = !self.locked || self.known_repo_id.is_empty();
        let (failed, blocked) = match self.session.read(cx).opening() {
            Opening::Failed(error) if needs_open => (Some(error_text(error)), false),
            Opening::Answered(opened) => (None, needs_open && opened.kind != "ok"),
            _ => (None, false),
        };
        // The side panel names its repository; the locked window has its own header.
        let head = self.repos.as_ref().and_then(|repos| {
            let record = repos.read(cx).record(&self.code_repo_id)?;
            Some(crate::chrome::repo_head(record))
        });
        let root = root.children(head);
        if let Some(error) = failed {
            let args = [("error", Arg::from(error.as_str()))];
            let message = t(cx, git::APP_BOOT_ERROR_ERROR, &args);
            let session = self.session.clone();
            let retry = move |_: &mut Window, cx: &mut App| {
                session.update(cx, |session, cx| session.open(cx));
            };
            let failure = QueryState::Failed {
                message: message.into(),
                retry: Some(Rc::new(retry)),
            };
            let state = query_state(QueryVariant::Pane, failure, cx)
                .error_testid("boot-error")
                .retry_testid("boot-retry")
                .element();
            return mark("repo-review-host", root.child(state));
        }
        if blocked {
            let hint = empty_state(t(cx, git::REVIEW_START_TITLE, &[]))
                .icon("repo")
                .description(t(cx, git::REVIEW_NO_REPO_EMPTY_HINT, &[]))
                .fill(true);
            return mark("repo-review-host", root.child(hint));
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
        let mut root = root
            .child(mark("live-announcements", sr_only(self.live.clone())))
            .child(self.header(cx));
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
            root = root.child(v_flex().flex_1().min_h_0().child(body));
        }
        mark("repo-review-host", root)
    }
}
