//! What frames the commit list: head, toolbar, and the panels shown instead of a graph.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use kira_core::text::t;
use kira_git_state::graph_view::Loading;
use kira_git_state::operation::describe_in_progress;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::picker::picker_popover;
use kira_ui::{
    controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge, empty_state},
    icon::icon,
    mark::{mark, text},
    tokens::{colours, lengths},
};
use kira_wire::gitclient::GitStatus;
use kira_wire::gitrpc::RepoOpenResult;

use crate::refs_popover::track_text;
use crate::view::{RepoGraphView, press};

/// The remote names of `refs` and the one a fetch without a name goes to: the current branch's
/// upstream, else `origin`, else the first.
fn default_remote(refs: &kira_wire::gitsession::RefsResult) -> Option<String> {
    let mut names: Vec<&str> = refs
        .remote_branches
        .iter()
        .filter_map(|row| row.short_name.split_once('/').map(|(name, _)| name))
        .collect();
    names.sort_by(|a, b| kira_i18n::collate::natural_cmp(a, b));
    names.dedup();
    let upstream = refs
        .branches
        .iter()
        .find(|row| row.is_head)
        .and_then(|row| row.upstream.as_deref());
    names
        .iter()
        .find(|name| {
            upstream.is_some_and(|u| u.strip_prefix(*name).is_some_and(|r| r.starts_with('/')))
        })
        .or_else(|| names.iter().find(|name| **name == "origin"))
        .or_else(|| names.first())
        .map(|name| (*name).to_owned())
}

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
            empty_state(title).icon("warning").description(detail),
        )
        .into_any_element()
    }

    /// Git cannot be used, or the folder is no repository.
    pub(crate) fn blocked_panel(&self, opened: &RepoOpenResult, cx: &Context<Self>) -> AnyElement {
        match opened.git.as_ref().filter(|git| git.kind != "ok") {
            Some(status) => self.unusable_panel(status, cx),
            None => mark(
                "no-repository-panel",
                empty_state(t(cx, git::NO_REPOSITORY_OPEN_TITLE, &[]))
                    .icon("source-control")
                    .description(t(cx, git::NO_REPOSITORY_NOT_REPOSITORY_DESCRIPTION, &[])),
            )
            .into_any_element(),
        }
    }

    pub(crate) fn empty_repository(&self, branch: &str, cx: &Context<Self>) -> AnyElement {
        let description = t(
            cx,
            git::EMPTY_REPOSITORY_DESCRIPTION,
            &[("branch", Arg::from(branch))],
        );
        mark(
            "empty-repository-panel",
            empty_state(t(cx, git::EMPTY_REPOSITORY_TITLE, &[]))
                .icon("git-commit")
                .description(description),
        )
        .into_any_element()
    }

    pub(crate) fn head_bar(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let repo = self.repo_record(cx)?;
        let parent = repo
            .root
            .trim_end_matches('/')
            .rsplit('/')
            .nth(1)
            .map(|dir| format!("{dir}/"));
        let mut name = div().flex().min_w_0();
        if let Some(dir) = parent {
            name = name.child(div().text_color(colours::FG_MUTED.hsla()).child(text(dir)));
        }
        let mut bar = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_4))
            .px(px(lengths::S_4))
            .h(px(lengths::BAR_H))
            .flex_none()
            .child(icon("source-control"))
            .child(mark(
                "git-view-head-name",
                name.child(text(repo.name.clone())),
            ));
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
            bar = bar.child(div().flex_1()).child(
                badge("git-view-head-operation")
                    .variant(BadgeVariant::Warn)
                    .label(t(cx, message, &params)),
            );
        }
        Some(
            mark("git-view-head", bar)
                .data("hue", repo.color.clone())
                .into_any_element(),
        )
    }

    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let session = self.session.read(cx);
        let loading = session.graph.read(cx).loading();
        let remote = default_remote(session.refs.read(cx).listed());
        let ops = session.ops.read(cx);
        let (busy, remote_op) = (ops.busy(), ops.active_remote_op());
        let collapsed = self.view.collapse_branches;
        let search_open = self.view.search_open;
        let stopped = ops.auto_fetch().is_some();
        let auto_remote = remote.clone();
        let head = match session.refs.read(cx).head() {
            None => "\u{2026}".to_owned(),
            Some(head) if head.kind == "branch" => head.name.clone(),
            Some(head) if head.kind == "unborn" => {
                let params = [("name", Arg::from(head.name.as_str()))];
                t(cx, git::PICKER_UNBORN_LABEL, &params)
            }
            Some(head) => head.sha.chars().take(7).collect(),
        };

        let popover = self.refs_popover.clone();
        let this = cx.entity().downgrade();
        let branches = picker_popover("branch-trigger", head, move |_, _, _| {
            popover.clone().into_any_element()
        })
        .width(384.0)
        .open(self.refs_open)
        .on_open_change(move |open, window, cx| {
            this.update(cx, |this, cx| this.set_refs_open(open, window, cx))
                .ok();
        });

        let mut bar = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .px(px(lengths::S_4))
            .h(px(lengths::BAR_H))
            .flex_none()
            .child(branches)
            .child(
                action_button("refresh-button")
                    .size(ButtonSize::IconSm)
                    .icon("refresh")
                    .name(t(cx, common::ACTION_REFRESH_LABEL, &[]))
                    .pending(loading == Loading::Refreshing)
                    .disabled(loading == Loading::LoadingMore || loading == Loading::Streaming)
                    .on_press(press(cx, |this, _, cx| this.refresh(cx))),
            );
        if let Some(remote) = remote {
            bar = bar.child(
                action_button("fetch-button")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("cloud-download")
                    .label(t(cx, git::TOOLBAR_FETCH_LABEL, &[]))
                    .disabled(busy)
                    .on_press(press(cx, move |this, _, cx| {
                        let ops = this.session.read(cx).ops.clone();
                        // The outcome is read off the store: a failure reaches the banner.
                        drop(ops.update(cx, |ops, cx| ops.run_fetch(remote.clone(), cx)));
                    })),
            );
        }
        bar = bar.child(separator());
        if stopped {
            let remote = auto_remote.filter(|_| !busy);
            bar = bar.child(
                action_button("autofetch-stopped")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("warning")
                    .label(t(cx, git::TOOLBAR_AUTO_FETCH_STOPPED_LABEL, &[]))
                    .on_press(press(cx, move |this, _, cx| {
                        if let Some(remote) = remote.clone() {
                            let ops = this.session.read(cx).ops.clone();
                            drop(ops.update(cx, |ops, cx| ops.run_fetch(remote, cx)));
                        }
                    })),
            );
        }
        bar = bar.child(div().flex_1()).child(separator()).child(
            action_button("graph-collapse-toggle")
                .size(ButtonSize::IconSm)
                .icon("list-tree")
                .name(t(cx, git::TOOLBAR_COLLAPSE_BRANCHES_TOOLTIP, &[]))
                .pressed(collapsed)
                .on_press(press(cx, |this, _, cx| this.toggle_collapse(cx))),
        );
        bar = bar.child(
            action_button("search-toggle-button")
                .size(ButtonSize::IconSm)
                .icon("search")
                .name(t(cx, common::ACTION_SEARCH_LABEL, &[]))
                .pressed(search_open)
                .on_press(press(cx, |this, window, cx| {
                    let open = !this.view.search_open;
                    this.set_search_open(open, window, cx);
                })),
        );
        bar = bar.child(
            action_button("repo-settings-button")
                .size(ButtonSize::IconSm)
                .icon("settings-gear")
                .name(t(cx, git::TOOLBAR_REPO_SETTINGS_TOOLTIP, &[]))
                .on_press(press(cx, |this, window, cx| this.open_settings(window, cx))),
        );
        if remote_op.is_some() {
            bar = bar.child(mark(
                "remote-progress",
                div().flex().items_center().child(
                    action_button("remote-cancel")
                        .size(ButtonSize::IconSm)
                        .icon("debug-stop")
                        .name(t(cx, common::ACTION_CANCEL_LABEL, &[]))
                        .on_press(press(cx, |this, _, cx| {
                            let ops = this.session.read(cx).ops.clone();
                            ops.update(cx, |ops, cx| ops.cancel_remote(cx)).detach();
                        })),
                ),
            ));
        }
        let bar = bar.id("git-toolbar").role(Role::Toolbar);
        mark("git-toolbar", bar).into_any_element()
    }
}

/// The 1x14 gap between toolbar groups.
fn separator() -> impl IntoElement {
    mark(
        "toolbar-separator",
        div().flex_none().w(px(1.0)).h(px(14.0)),
    )
}
