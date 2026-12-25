//! The rows of the repository list: a repository, its worktrees and what the list has to say.

use gpui::{
    AnyElement, App, Entity, FocusHandle, InteractiveElement as _, IntoElement as _,
    ParentElement as _, Role, SharedString, StatefulInteractiveElement as _, Styled as _,
    WeakEntity, div, px,
};
use kira_core::repos::CodeRepos;
use kira_core::stores::Shared;
use kira_core::terminals::TerminalStore;
use kira_core::text::t;
use kira_core::view::hue;
use kira_core::workspace::{WorkspaceStore, repo_id_of_workspace};
use kira_git_state::repo_heads::RepoHeads;
use kira_git_state::worktree::worktree_label;
use kira_i18n::messages::catalog::{common, space};
use kira_ui::forms::InlineEdit;
use kira_ui::icon::icon;
use kira_ui::list::ListHandle;
use kira_ui::mark::{Mark, mark, text};
use kira_ui::overlay::DelayedTooltip as _;
use kira_ui::overlay::tooltip;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_ui::tree::{RowShell, row_shell_marked, row_surface};
use kira_wire::gitsession::WorktreeEntry;
use kira_wire::model::CodeRepo;

use crate::repo_list::RepoList;
use crate::{ICON, ICON_SM};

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
        testid: &'static str,
        message: String,
    },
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
    .cursor_pointer()
    .track_focus(&view.focus(&repo.id, stop, cx))
    .child(
        div()
            .flex_none()
            .text_color(if open {
                colours::FG.hsla()
            } else {
                colours::FG_MUTED.hsla()
            })
            .child(icon("source-control").size(ICON)),
    );
    let editor = view.renaming.as_ref().filter(|(id, _)| *id == repo.id);
    body = match editor.and_then(|(_, editor)| editor.clone()) {
        // A click in the field must not reach the row, which would take the focus and end the edit.
        Some(editor) => body.child(
            div()
                .id("rename")
                .flex_1()
                .min_w_0()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(editor),
        ),
        None => {
            let mut name = div()
                .id("name")
                .flex_1()
                .min_w_0()
                .truncate()
                .delayed_tooltip(tooltip(repo.root.clone(), None))
                .child(text(repo.name.clone()));
            if repo.hidden {
                name = name.text_color(colours::FG_MUTED.hsla());
            }
            body.child(name)
        }
    };
    if repo.hidden {
        body = body.child(mark(
            "repo-hidden-mark",
            div().child(icon("eye-closed").size(ICON)),
        ));
    }
    let head = view.heads.read(cx).label(&repo.id, cx);
    if !head.is_empty() {
        body = body.child(mark(
            "repo-head",
            div()
                .text_scale(TextSize::Sm)
                .max_w(gpui::relative(5.0 / 12.0))
                .truncate()
                .text_color(colours::FG_SUBTLE.hsla())
                .child(text(head)),
        ));
    }
    body = terminals(body, &repo.root, cx);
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
        .gap(px(lengths::S_2))
        .role(Role::ListBoxOption)
        .cursor_pointer()
        .track_focus(&focus)
        .child(icon("git-branch").size(ICON));
    let name = div()
        .id("name")
        .flex_1()
        .min_w_0()
        .truncate()
        .delayed_tooltip(tooltip(entry.path.clone(), None))
        .child(text(label));
    if !(entry.is_current || open || selected) {
        body = body.text_color(colours::FG_MUTED.hsla());
    }
    body = body.child(name);
    if entry.is_main {
        body = body.child(
            div()
                .id("badge")
                .text_scale(TextSize::Sm)
                .text_color(colours::FG_SUBTLE.hsla())
                .delayed_tooltip(tooltip(t(cx, common::MAIN_WORKTREE_TOOLTIP, &[]), None))
                .child(mark(
                    "worktree-badge",
                    div().child(text(t(cx, common::MAIN_LABEL, &[]))),
                )),
        );
    }
    body = terminals(body, &entry.path, cx);
    if let Some(lock) = &entry.locked {
        let reason = lock.reason.clone();
        let mut glyph = div().id("lock").child(icon("lock").size(ICON_SM));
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
                div().child(icon("terminal-bash").size(ICON_SM)),
            )),
    )
}

pub(crate) fn state_row(testid: &'static str, message: &str) -> Mark<gpui::Div> {
    mark(
        testid,
        div()
            .flex()
            .items_center()
            .size_full()
            .pl(px(lengths::S_5 * 2.0))
            .text_color(colours::FG_MUTED.hsla())
            .child(text(message.to_owned())),
    )
}
