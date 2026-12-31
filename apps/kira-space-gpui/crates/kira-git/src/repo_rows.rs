//! The rows of the repository list: a repository, its worktrees and what the list has to say.

use gpui::{
    AnyElement, App, Entity, FocusHandle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, div,
};
use kira_core::repos::CodeRepos;
use kira_core::stores::Shared;
use kira_core::terminals::TerminalStore;
use kira_core::text::t;
use kira_core::view::hue;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_core::workspace::{WorkspaceStore, repo_id_of_workspace};
use kira_git_state::repo_heads::RepoHeads;
use kira_git_state::worktree::worktree_label;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::controls::hint;
use kira_ui::controls::{clipped, clipped_inked};
use kira_ui::forms::InlineEdit;
use kira_ui::icon::icon;
use kira_ui::list::{ListHandle, row_editor};
use kira_ui::mark::{Mark, mark};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip;
use kira_ui::scale::IconSize;
use kira_ui::scale::REPO_HINT_SHARE;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::tokens::{Colour, colours};
use kira_ui::tree::{RowShell, row_shell_marked, row_surface};
use kira_wire::gitsession::WorktreeEntry;
use kira_wire::model::CodeRepo;

use crate::repo_list::RepoList;

#[derive(Clone)]
pub(crate) enum Item {
    Repo(String),
    Worktree {
        repo: String,
        path: String,
        main: bool,
    },
    State {
        repo: String,
        read: Read,
    },
}

/// What a worktree list says while it has no rows to show, or after it failed.
#[derive(Clone)]
pub(crate) enum Read {
    Failed(String),
    Loading,
    Empty,
}

impl Read {
    pub(crate) fn testid(&self) -> &'static str {
        match self {
            Self::Failed(_) => "repo-worktree-error",
            Self::Loading => "repo-worktree-loading",
            Self::Empty => "repo-worktree-empty",
        }
    }
}

impl Item {
    pub(crate) fn key(&self) -> SharedString {
        match self {
            Self::Repo(id) => id.clone().into(),
            Self::Worktree { repo, path, .. } => format!("wt:{repo}:{path}").into(),
            Self::State { repo, .. } => format!("state:{repo}").into(),
        }
    }

    pub(crate) fn repo(&self) -> &str {
        match self {
            Self::Repo(repo) | Self::Worktree { repo, .. } | Self::State { repo, .. } => repo,
        }
    }
}

/// What the rows read.
pub(crate) struct View {
    pub list: ListHandle,
    pub panel: WeakEntity<RepoList>,
    pub repos: Entity<CodeRepos>,
    pub workspace: Entity<WorkspaceStore>,
    pub heads: Entity<RepoHeads>,
    pub renaming: Option<(String, Option<Entity<InlineEdit>>)>,
}

impl View {
    /// Each row holds the focus itself, `stop` in the tab order.
    fn focus(&self, key: &str, stop: bool, cx: &App) -> FocusHandle {
        self.list.row_focus(key, stop, cx)
    }

    fn is_active(&self, id: &str, cx: &App) -> bool {
        repo_id_of_workspace(self.workspace.read(cx).active()) == Some(id)
    }

    fn shell(
        &self,
        key: SharedString,
        label: &str,
        color: &str,
        depth: usize,
        expanded: Option<bool>,
        selected: bool,
    ) -> RowShell {
        RowShell {
            key,
            label: label.to_owned().into(),
            depth,
            has_children: expanded.is_some(),
            expanded: expanded == Some(true),
            loading: false,
            selected,
            band: hue::band(color),
        }
    }
}

pub(crate) fn repo_row(
    view: &View,
    repo: &CodeRepo,
    expanded: bool,
    stop: bool,
    cx: &mut App,
) -> AnyElement {
    let selected = view.is_active(&repo.id, cx);
    let open = view.workspace.read(cx).open_repos().contains(&repo.id);
    let twisty = if expanded {
        common::ACTION_COLLAPSE_LABEL
    } else {
        common::ACTION_EXPAND_LABEL
    };
    let shell = view.shell(
        repo.id.clone().into(),
        &repo.name,
        &repo.color,
        0,
        Some(expanded),
        selected,
    );
    let (panel, id) = (view.panel.clone(), repo.id.clone());
    let mut body = row_shell_marked(
        &shell,
        "repo-row-expand",
        t(cx, twisty, &[]),
        move |_, cx| {
            panel.update(cx, |panel, cx| panel.toggle(&id, cx)).ok();
        },
    )
    .role(Role::ListBoxOption)
    .track_focus(&view.focus(&repo.id, stop, cx))
    .child(icon("source-control").sized(IconSize::Sm).ink(if open {
        colours::FG.hsla()
    } else {
        colours::FG_MUTED.hsla()
    }));
    let editor = view.renaming.as_ref().filter(|(id, _)| *id == repo.id);
    body = match editor.and_then(|(_, editor)| editor.clone()) {
        Some(editor) => body.child(row_editor(editor).flex_1().min_w_0()),
        None => {
            let name = if repo.hidden {
                clipped_inked(colours::FG_MUTED, repo.name.clone())
            } else {
                clipped(repo.name.clone())
            };
            body.child(
                name.id("name")
                    .flex_1()
                    .delayed_tooltip(tooltip(repo.root.clone(), None)),
            )
        }
    };
    if repo.hidden {
        body = body.child(mark(
            "repo-hidden-mark",
            div().child(icon("eye-closed").sized(IconSize::Sm)),
        ));
    }
    let head = view.heads.read(cx).label(&repo.id, cx);
    if !head.is_empty() {
        body = body.child(mark(
            "repo-head",
            hint(head).max_w(gpui::relative(REPO_HINT_SHARE)).truncate(),
        ));
    }
    body = terminals(body, &repo.root, colours::FG, cx);
    mark("repo-row", body)
        .roving(&view.focus(&repo.id, stop, cx))
        .data("repo-id", repo.id.clone())
        .data("hue", hue::resolved(&repo.color).to_owned())
        .flag("selected", selected)
        .into_any_element()
}

pub(crate) fn worktree_row(
    view: &View,
    repo: &CodeRepo,
    entry: Option<WorktreeEntry>,
    stop: bool,
    cx: &mut App,
) -> AnyElement {
    let Some(entry) = entry else {
        return div().into_any_element();
    };
    let record = view
        .repos
        .read(cx)
        .record_for_path(&entry.path)
        .map(|r| r.id.clone());
    let selected = record.as_ref().is_some_and(|id| view.is_active(id, cx));
    let open = record
        .as_ref()
        .is_some_and(|id| view.workspace.read(cx).open_repos().contains(id));
    let label = worktree_label(&entry);
    let key = SharedString::from(format!("wt:{}:{}", repo.id, entry.path));
    let focus = view.focus(&key, stop, cx);
    let shell = view.shell(key, &label, &repo.color, 1, None, selected);
    // A worktree has no twisty column: its icon sits at the row's own indent.
    let mut body = row_surface(&shell)
        .gap_by(Space::S2)
        .role(Role::ListBoxOption)
        .track_focus(&focus);
    // A worktree that is neither current nor open is muted whole.
    let ink = if entry.is_current || open || selected {
        colours::FG
    } else {
        colours::FG_MUTED
    };
    body = body.child(icon("git-branch").sized(IconSize::Sm).ink(ink.hsla()));
    let name = clipped_inked(ink, label)
        .id("name")
        .flex_1()
        .delayed_tooltip(tooltip(entry.path.clone(), None));
    body = body.child(name);
    if entry.is_main {
        body = body.child(
            div()
                .id("badge")
                .delayed_tooltip(tooltip(t(cx, common::MAIN_WORKTREE_TOOLTIP, &[]), None))
                .child(mark("worktree-badge", hint(t(cx, common::MAIN_LABEL, &[])))),
        );
    }
    body = terminals(body, &entry.path, ink, cx);
    if let Some(lock) = &entry.locked {
        let reason = lock.reason.clone();
        let mut glyph = div()
            .id("lock")
            .child(icon("lock").sized(IconSize::Xs).ink(ink.hsla()));
        if !reason.is_empty() {
            glyph = glyph.delayed_tooltip(tooltip(reason, None));
        }
        body = body.child(glyph);
    }
    mark("repo-worktree-row", body)
        .roving(&focus)
        .data("worktree-path", entry.path.clone())
        .data("hue", hue::resolved(&repo.color).to_owned())
        .flag("selected", selected)
        .into_any_element()
}

/// The mark of the shells running at `path`.
fn terminals(
    body: gpui::Stateful<gpui::Div>,
    path: &str,
    ink: Colour,
    cx: &mut App,
) -> gpui::Stateful<gpui::Div> {
    let count = Shared::<TerminalStore>::try_get(cx)
        .map_or(0, |store| store.read(cx).terminals.count_at_path(path));
    if count == 0 {
        return body;
    }
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    let tip = t(
        cx,
        space::REPO_PANEL_TERMINAL_OPEN_TOOLTIP,
        &[("count", count.into())],
    );
    body.child(
        div()
            .id("terminals")
            .flex_none()
            .delayed_tooltip(tooltip(tip, None))
            .child(mark(
                "repo-terminal-indicator",
                div().child(icon("terminal-bash").sized(IconSize::Xs).ink(ink.hsla())),
            )),
    )
}

pub(crate) fn state_row(read: &Read, cx: &App) -> Mark<gpui::Div> {
    let testid = read.testid();
    let state = match read {
        Read::Failed(error) => QueryState::Failed {
            message: error.clone().into(),
            retry: None,
        },
        Read::Loading => QueryState::Loading,
        Read::Empty => QueryState::Empty {
            glyph: "git-branch",
            title: t(cx, space::REPO_PANEL_NO_WORKTREES_EMPTY, &[]).into(),
            hint: None,
            testid,
        },
    };
    mark(
        testid,
        div()
            .flex()
            .items_center()
            .size_full()
            .pl(Space::S5.px() * 2.0)
            .child(query_state(QueryVariant::Inline, state, cx).element()),
    )
}
