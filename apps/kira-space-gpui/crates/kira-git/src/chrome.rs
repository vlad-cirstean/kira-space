//! What frames the commit list: head, and the panels shown instead of a graph.

use std::rc::Rc;

use gpui::{
    AnyElement, Context, HighlightStyle, IntoElement, ParentElement as _, Styled as _, div,
};
use kira_core::text::{picker_labels, t};
use kira_core::view::hue;
use kira_core::view::query_state::{QueryState, QueryVariant, query_state};
use kira_git_state::operation::describe_in_progress;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::git;
use kira_ui::controls::clipped_tip;
use kira_ui::scale::IconSize;
use kira_ui::{
    controls::{BadgeVariant, badge, empty_state, error_alert},
    icon::icon,
    mark::{mark, text},
    panel::{Toolbar, toolbar},
    picker::{ProjectItem, inline_picker, project_options, project_picker},
    tokens::colours,
};
use kira_wire::gitclient::GitStatus;
use kira_wire::gitrpc::RepoOpenResult;
use kira_wire::model::CodeRepo;

use crate::refs_popover::track_text;
use crate::view::{RepoGraphView, press};

fn blocked_copy(status: &GitStatus, cx: &gpui::App) -> (String, String) {
    match status.kind.as_str() {
        "notFound" => {
            let detail = if status.probed.is_empty() {
                t(cx, git::BLOCKED_NOT_FOUND_NO_PATHS_BODY, &[])
            } else {
                let paths = status.probed.join(", ");
                t(
                    cx,
                    git::BLOCKED_NOT_FOUND_BODY,
                    &[("paths", Arg::from(paths.as_str()))],
                )
            };
            (t(cx, git::BLOCKED_NOT_FOUND_TITLE, &[]), detail)
        }
        "tooOld" => {
            let command = if cfg!(target_os = "macos") {
                "brew upgrade git".to_owned()
            } else if cfg!(target_os = "windows") {
                "winget upgrade --id Git.Git".to_owned()
            } else {
                t(cx, git::BLOCKED_UPGRADE_LINUX_EXAMPLE, &[])
            };
            let detail = t(
                cx,
                git::BLOCKED_TOO_OLD_BODY,
                &[
                    ("detected", Arg::from(status.detected.as_str())),
                    ("path", Arg::from(status.path.as_str())),
                    ("required", Arg::from(status.required.as_str())),
                    ("command", Arg::from(command.as_str())),
                ],
            );
            (t(cx, git::BLOCKED_TOO_OLD_TITLE, &[]), detail)
        }
        _ => {
            let detail = t(
                cx,
                git::BLOCKED_UNUSABLE_ERROR,
                &[
                    ("path", Arg::from(status.path.as_str())),
                    ("reason", Arg::from(status.reason.as_str())),
                ],
            );
            (t(cx, git::BLOCKED_UNUSABLE_TITLE, &[]), detail)
        }
    }
}

impl RepoGraphView {
    pub(crate) fn unusable_panel(&self, status: &GitStatus, cx: &Context<Self>) -> AnyElement {
        let (title, detail) = blocked_copy(status, cx);
        mark(
            "git-blocked-panel",
            empty_state(title)
                .icon("warning")
                .description(detail)
                .fill(true),
        )
        .into_any_element()
    }

    /// Git cannot be used, or the folder is no repository.
    pub(crate) fn blocked_panel(
        &mut self,
        opened: &RepoOpenResult,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match opened.git.as_ref().filter(|git| git.kind != "ok") {
            Some(status) => self.unusable_panel(status, cx),
            None => self.no_repository(None, cx),
        }
    }

    /// Offers the workspace's folder to open again, as it may have become a repository since.
    /// `open_error` is why the last pick failed.
    pub(crate) fn no_repository(
        &mut self,
        open_error: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.read_folders_once(cx);
        let panel = empty_state(t(cx, git::NO_REPOSITORY_OPEN_TITLE, &[]))
            .icon("source-control")
            .fill(true);
        let failed = self.folders.error().map(|error| {
            let args = [("error", Arg::from(error))];
            t(cx, git::NO_REPOSITORY_REFRESH_ERROR_ERROR, &args)
        });
        let panel = match (self.repo_record(cx), failed) {
            (Some(repo), _) => panel.child(self.folder_picker(repo, cx)),
            (None, Some(failed)) => {
                let read = QueryState::Failed {
                    message: failed.into(),
                    retry: Some(Rc::new(press(cx, |this, _, cx| this.read_folders(cx)))),
                };
                panel.child(
                    query_state(QueryVariant::Inline, read, cx)
                        .error_testid("no-repository-refresh-error")
                        .retry_testid("no-repository-retry")
                        .element(),
                )
            }
            (None, None) => {
                panel.description(t(cx, git::NO_REPOSITORY_NOT_REPOSITORY_DESCRIPTION, &[]))
            }
        };
        let said = open_error.map(|error| {
            t(
                cx,
                git::NO_REPOSITORY_OPEN_ERROR_ERROR,
                &[("error", Arg::from(error))],
            )
        });
        let panel = panel.children(error_alert("no-repository-pick-error", said));
        mark("no-repository-panel", panel).into_any_element()
    }

    fn folder_picker(&self, repo: CodeRepo, cx: &Context<Self>) -> AnyElement {
        let options = project_options(&[ProjectItem {
            id: repo.root.clone().into(),
            name: repo.name.into(),
            path: repo.root.into(),
            current: false,
        }]);
        let session = self.session.clone();
        let view = cx.weak_entity();
        let picker = project_picker("no-repository", options, picker_labels(cx))
            .placeholder(t(cx, git::NO_REPOSITORY_OPEN_TITLE, &[]))
            .on_select(move |path, _, cx| {
                view.update(cx, |view, _| view.picked_folder = true).ok();
                session.update(cx, |session, cx| session.switch_to(path, cx));
            });
        inline_picker(picker).into_any_element()
    }

    pub(crate) fn empty_repository(&self, branch: &str, cx: &Context<Self>) -> AnyElement {
        // A slot marker finds where the sentence puts the branch.
        const SLOT: &str = "\u{1}";
        let sentence = t(
            cx,
            git::EMPTY_REPOSITORY_DESCRIPTION,
            &[("branch", Arg::from(SLOT))],
        );
        let at = sentence.find(SLOT);
        let description = sentence.replacen(SLOT, branch, 1);
        let mut panel = empty_state(t(cx, git::EMPTY_REPOSITORY_TITLE, &[]))
            .icon("git-commit")
            .description(description)
            .fill(true);
        if let Some(at) = at {
            panel = panel.strong(at..at + branch.len());
        }
        mark("empty-repository-panel", panel).into_any_element()
    }

    pub(crate) fn head_bar(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let repo = self.repo_record(cx)?;
        let mut bar = head_name(&repo);
        let session = self.session.read(cx);
        let refs = session.refs.read(cx);
        if let Some(head) = refs.head() {
            let label = if head.kind == "detached" {
                "detached".to_owned()
            } else {
                head.name.clone()
            };
            bar = bar.child(badge("git-view-head-branch").label(label));
        }
        let sync = refs
            .listed()
            .branches
            .iter()
            .find(|branch| branch.is_head)
            .and_then(|branch| track_text(&branch.track))
            .filter(|track| track != "gone");
        if let Some(sync) = sync {
            bar = bar.child(badge("git-view-head-sync").label(sync));
        }
        let ops = session.ops.read(cx);
        if let Some(op) = ops.status().and_then(|status| status.in_progress.as_ref()) {
            let (message, param) = describe_in_progress(op);
            let params: Vec<(&str, Arg)> = param
                .iter()
                .map(|(key, value)| (*key, Arg::from(value.as_str())))
                .collect();
            bar = bar.end(
                badge("git-view-head-operation")
                    .variant(BadgeVariant::Warn)
                    .label(t(cx, message, &params)),
            );
        }
        Some(head_banded(bar, &repo))
    }
}

/// The view head's start: the repository's parent folder, dimmed, and its name.
fn head_name(repo: &CodeRepo) -> Toolbar {
    let parent = repo
        .root
        .trim_end_matches('/')
        .rsplit('/')
        .nth(1)
        .map(|dir| format!("{dir}/"));
    let dir = parent.unwrap_or_default();
    let subtle = HighlightStyle {
        color: Some(colours::FG_SUBTLE.hsla()),
        ..HighlightStyle::default()
    };
    let full = format!("{dir}{}", repo.name);
    let words = text(full.clone()).highlights([(0..dir.len(), subtle)]);
    let name = div()
        .min_w_0()
        .child(clipped_tip("git-view-head-name", full).drawn(words));
    toolbar()
        .child(
            icon("source-control")
                .sized(IconSize::Sm)
                .ink(colours::FG_MUTED.hsla()),
        )
        .child(mark("git-view-head-name", name))
}

/// The view head in the repository's colour.
fn head_banded(bar: Toolbar, repo: &CodeRepo) -> AnyElement {
    let bar = bar.band(hue::band(&repo.color).map(|(rest, _)| rest.hsla()));
    mark("git-view-head", bar)
        .data("hue", hue::resolved(&repo.color).to_owned())
        .into_any_element()
}

/// The view head of a view that shows no branch of its own.
pub(crate) fn repo_head(repo: &CodeRepo) -> AnyElement {
    head_banded(head_name(repo), repo)
}
