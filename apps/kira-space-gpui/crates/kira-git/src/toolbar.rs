//! The graph toolbar: branch picker, refresh, fetch, pull, push, stash and the view toggles.

use gpui::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, Role,
    StatefulInteractiveElement as _, Styled as _, div, px,
};
use kira_core::dialogs::context_menu::{Entry, MenuItem};
use kira_core::shortcuts::{ShortcutId, chord};
use kira_core::text::short_sha;
use kira_core::text::t;
use kira_core::view::overlays::{self, OverlayRegistry};
use kira_git_state::graph_view::Loading;
use kira_git_state::notice::auto_fetch_stopped;
use kira_i18n::Arg;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, git};
use kira_ui::overlay::tooltip::{TooltipCard, tooltip_card};
use kira_ui::picker::picker_popover;
use kira_ui::{
    controls::{
        ActionButton, ButtonSize, ButtonVariant, SpinnerIcon, Tone, action_button, spinner,
    },
    mark::{mark, text},
    tokens::{colours, lengths},
};
use kira_wire::gitpreflight::{PullStrategy, PullStrategySource};

use crate::view::{RepoGraphView, press};

/// The first entry of the pull menu, which tells it apart from another open menu.
const DEFAULT_PULL: &str = "pull-strategy-default";

/// What the pull, push and stash buttons read.
struct Transfer {
    remote: Option<String>,
    branch: Option<String>,
    disabled: bool,
    stash_disabled: bool,
    last_pull: Option<(PullStrategy, PullStrategySource)>,
}

fn strategy_label(strategy: &PullStrategy, cx: &gpui::App) -> String {
    let message = match strategy.0.as_ref() {
        "ff-only" => git::PULL_STRATEGY_FF_ONLY_OPTION,
        "merge" => common::MERGE_LABEL,
        _ => common::REBASE_LABEL,
    };
    t(cx, message, &[])
}

/// The one wording of where a pull strategy came from.
fn source_label(source: &PullStrategySource, cx: &gpui::App) -> String {
    let (message, params): (Message, &[(&str, &str)]) = match source.0.as_ref() {
        "explicit" => (git::PULL_STRATEGY_EXPLICIT_STATUS, &[]),
        "setting" => (
            git::PULL_STRATEGY_SETTING_STATUS,
            &[("setting", "pull.strategy")],
        ),
        "branchConfig" => (git::PULL_STRATEGY_BRANCH_CONFIG_STATUS, &[]),
        "pullConfig" => (
            git::PULL_STRATEGY_PULL_CONFIG_STATUS,
            &[("rebase", "pull.rebase"), ("ff", "pull.ff")],
        ),
        _ => (git::PULL_STRATEGY_DEFAULT_STATUS, &[]),
    };
    let params: Vec<(&str, Arg)> = params.iter().map(|(k, v)| (*k, Arg::from(*v))).collect();
    t(cx, message, &params)
}

/// The remotes `refs` has branches of.
pub(crate) fn remote_names(refs: &kira_wire::gitsession::RefsResult) -> Vec<&str> {
    let mut names: Vec<&str> = refs
        .remote_branches
        .iter()
        .filter_map(|row| row.short_name.split_once('/').map(|(name, _)| name))
        .collect();
    names.sort_by(|a, b| kira_i18n::collate::natural_cmp(a, b));
    names.dedup();
    names
}

/// The one a fetch without a name goes to: the current branch's
/// upstream, else `origin`, else the first.
fn default_remote(refs: &kira_wire::gitsession::RefsResult) -> Option<String> {
    let names = remote_names(refs);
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

impl RepoGraphView {
    pub(crate) fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        let session = self.session.read(cx);
        let loading = session.graph.read(cx).loading();
        let change_pending = session.graph.read(cx).change_pending();
        let remote = default_remote(session.refs.read(cx).listed());
        let ops = session.ops.read(cx);
        let busy = ops.busy();
        let branch = session.refs.read(cx).current_branch_name();
        let status = ops.status();
        let conflicted = status.is_none_or(|status| status.in_progress.is_some());
        let transfer = Transfer {
            branch: branch.map(str::to_owned),
            remote: remote.clone(),
            disabled: branch.is_none() || busy || conflicted,
            stash_disabled: busy || status.is_none_or(|status| status.is_clean),
            last_pull: ops.pull_strategy().cloned(),
        };
        let collapsed = self.view.collapse_branches;
        let search_open = self.view.search_open;
        let stopped = ops.auto_fetch().map(|stopped| stopped.kind.clone());
        let auto_remote = remote.clone();
        let head = match session.refs.read(cx).head() {
            None => "\u{2026}".to_owned(),
            Some(head) if head.kind == "branch" => head.name.clone(),
            Some(head) if head.kind == "unborn" => {
                let params = [("name", Arg::from(head.name.as_str()))];
                t(cx, git::PICKER_UNBORN_LABEL, &params)
            }
            Some(head) => short_sha(&head.sha).to_owned(),
        };

        let popover = self.refs_popover.clone();
        let this = cx.entity().downgrade();
        let branches = picker_popover("branch-trigger", head, move |_, _, _| {
            popover.clone().into_any_element()
        })
        .icon("git-branch")
        .width(384.0)
        .open(self.refs_open)
        .on_open_change(move |open, window, cx| {
            // A row's menu lies outside the popup; the popup stays under it.
            if !open && overlays::menu_open(window, cx) {
                return;
            }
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
            .child(separator())
            .child(refresh_button(loading, change_pending, cx));
        if let Some(remote) = remote {
            let hint = t(
                cx,
                common::FETCH_TARGET_TOOLTIP,
                &[("name", Arg::from(remote.as_str()))],
            );
            bar = bar.child(separator()).child(
                action_button("fetch-button")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("cloud-download")
                    .label(t(cx, git::TOOLBAR_FETCH_LABEL, &[]))
                    .tooltip(tip(hint))
                    .disabled(busy)
                    .on_press(press(cx, move |this, _, cx| {
                        let ops = this.session.read(cx).ops.clone();
                        // The outcome is read off the store: a failure reaches the banner.
                        drop(ops.update(cx, |ops, cx| ops.run_fetch(remote.clone(), cx)));
                    })),
            );
        }
        if let Some(remote) = transfer.remote.clone() {
            bar = self.transfer_buttons(bar, remote, &transfer, cx);
        }
        bar = bar.child(separator());
        if let Some(kind) = stopped {
            let remote = auto_remote.filter(|_| !busy);
            bar = bar.child(
                action_button("autofetch-stopped")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("warning")
                    .label(t(cx, git::TOOLBAR_AUTO_FETCH_STOPPED_LABEL, &[]))
                    .tooltip(tip(auto_fetch_stopped(cx, &kind)))
                    .on_press(press(cx, move |this, _, cx| {
                        if let Some(remote) = remote.clone() {
                            let ops = this.session.read(cx).ops.clone();
                            drop(ops.update(cx, |ops, cx| ops.run_fetch(remote, cx)));
                        }
                    })),
            );
        }
        bar = bar
            .child(
                action_button("stash-changes-button")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("inbox")
                    .label(t(cx, git::TOOLBAR_STASH_LABEL, &[]))
                    .tooltip(tip(t(cx, git::TOOLBAR_STASH_TOOLTIP, &[])))
                    .disabled(transfer.stash_disabled)
                    .on_press(press(cx, |this, window, cx| this.open_stash(window, cx))),
            )
            .child(div().flex_1());
        bar = bar.child(
            action_button("graph-collapse-toggle")
                .size(ButtonSize::KiraIcon)
                .icon("list-tree")
                .name(t(cx, git::TOOLBAR_COLLAPSE_BRANCHES_TOOLTIP, &[]))
                .pressed(collapsed)
                .on_press(press(cx, |this, _, cx| this.toggle_collapse(cx))),
        );
        bar = bar.child(
            action_button("search-toggle-button")
                .size(ButtonSize::KiraIcon)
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
                .size(ButtonSize::KiraIcon)
                .icon("settings-gear")
                .name(t(cx, git::TOOLBAR_REPO_SETTINGS_TOOLTIP, &[]))
                .on_press(press(cx, |this, window, cx| this.open_settings(window, cx))),
        );
        if let Some(progress) = self.remote_progress(cx) {
            bar = bar.child(progress);
        }
        let bar = bar.id("git-toolbar").role(Role::Toolbar);
        mark("git-toolbar", bar).into_any_element()
    }
}

/// Refresh, dotted once the refs have moved and nothing has read them again.
fn refresh_button(
    loading: Loading,
    change_pending: bool,
    cx: &mut Context<RepoGraphView>,
) -> ActionButton {
    let name = t(cx, common::ACTION_REFRESH_LABEL, &[]);
    let card = if change_pending {
        tip(t(cx, git::TOOLBAR_REFRESH_PENDING_HINT, &[]))
    } else {
        tip(name.clone()).shortcut(chord(ShortcutId::ViewRefresh, cx))
    };
    let button = action_button("refresh-button")
        .size(ButtonSize::KiraIcon)
        .icon("refresh")
        .name(name)
        .tooltip(card)
        .pending(loading == Loading::Refreshing)
        .disabled(matches!(loading, Loading::LoadingMore | Loading::Streaming))
        .on_press(press(cx, |this, _, cx| this.refresh(cx)));
    if change_pending {
        button.dot(Tone::Info)
    } else {
        button
    }
}

/// The 1x14 gap between toolbar groups.
fn separator() -> impl IntoElement {
    mark(
        "toolbar-separator",
        div().flex_none().w(px(1.0)).h(px(14.0)),
    )
}

fn tip(content: String) -> TooltipCard {
    tooltip_card(content)
}

/// A button and the chevron that lists its variants.
fn split(main: impl IntoElement, chevron: impl IntoElement) -> impl IntoElement {
    div().flex().items_center().child(main).child(chevron)
}

fn pull_items(
    this: &gpui::WeakEntity<RepoGraphView>,
    remote: &str,
    branch: &str,
    preview: String,
    cx: &gpui::App,
) -> Vec<MenuItem> {
    let run = |id: &str, label: String, detail: Option<String>, strategy: Option<PullStrategy>| {
        let entry = Entry {
            id: id.to_owned().into(),
            label: label.into(),
            detail: detail.map(Into::into),
            ..Entry::default()
        };
        let (this, remote, branch) = (this.clone(), remote.to_owned(), branch.to_owned());
        MenuItem::item(entry, move |cx| {
            this.update(cx, |this, cx| {
                this.pull(remote.clone(), branch.clone(), strategy.clone(), cx);
            })
            .ok();
        })
    };
    let default = t(cx, git::TOOLBAR_PULL_DEFAULT_LABEL, &[]);
    let mut items = vec![run(
        DEFAULT_PULL,
        default,
        (!preview.is_empty()).then_some(preview),
        None,
    )];
    for strategy in [
        PullStrategy::FF_ONLY,
        PullStrategy::MERGE,
        PullStrategy::REBASE,
    ] {
        let id = format!("pull-strategy-{}", strategy.0);
        items.push(run(
            &id,
            strategy_label(&strategy, cx),
            None,
            Some(strategy),
        ));
    }
    items
}

impl RepoGraphView {
    fn pull(
        &mut self,
        remote: String,
        branch: String,
        strategy: Option<PullStrategy>,
        cx: &mut Context<Self>,
    ) {
        let ops = self.session.read(cx).ops.clone();
        drop(ops.update(cx, |ops, cx| ops.run_pull(remote, branch, strategy, cx)));
    }

    /// Opens at once and names the resolved default when the preflight answers.
    fn open_pull_menu(
        &mut self,
        remote: String,
        branch: String,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity().downgrade();
        let at = window.mouse_position();
        let resolving = t(cx, git::TOOLBAR_PULL_RESOLVING_LOADING, &[]);
        let items = pull_items(&this, &remote, &branch, resolving, cx);
        overlays::open_menu(window, at, items, cx);
        let ops = self.session.read(cx).ops.clone();
        let asked = ops.update(cx, |ops, cx| ops.preview_pull_strategy(branch.clone(), cx));
        let Some(asked) = asked else {
            return;
        };
        cx.spawn_in(window, async move |this, cx| {
            let preview = asked.await;
            this.update_in(cx, |_, window, cx| {
                let id = window.window_handle().window_id();
                let shown = OverlayRegistry::of(id, cx).is_some_and(|overlays| {
                    let menu = overlays.menu.read(cx);
                    menu.is_open()
                        && matches!(
                            menu.items().first(),
                            Some(MenuItem::Item { entry, .. }) if entry.id == DEFAULT_PULL
                        )
                });
                if !shown {
                    return;
                }
                // The preview is a hint only: without it the entry shows no detail.
                let detail = preview.map_or_else(
                    |_| String::new(),
                    |preview| {
                        let strategy = strategy_label(&preview.strategy, cx);
                        let source = source_label(&preview.source, cx);
                        t(
                            cx,
                            common::WITH_DETAIL_LABEL,
                            &[
                                ("first", Arg::from(strategy.as_str())),
                                ("second", Arg::from(source.as_str())),
                            ],
                        )
                    },
                );
                let items = pull_items(&cx.entity().downgrade(), &remote, &branch, detail, cx);
                overlays::open_menu(window, at, items, cx);
            })
            .ok();
        })
        .detach();
    }

    fn open_push_menu(
        &mut self,
        remote: String,
        branch: String,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let ops = self.session.read(cx).ops.clone();
        let entry = Entry {
            id: "force-push-trigger".into(),
            label: t(cx, git::MENU_FORCE_PUSH_LABEL, &[]).into(),
            ..Entry::default()
        };
        let force = MenuItem::action(entry, None, true, move |cx| {
            let (remote, branch) = (remote.clone(), branch.clone());
            drop(ops.update(cx, |ops, cx| ops.run_force_push(remote, branch, cx)));
        });
        overlays::open_menu(window, window.mouse_position(), vec![force], cx);
    }

    /// Pull and push of the current branch; neither shows on a detached head.
    fn transfer_buttons(
        &self,
        mut bar: gpui::Div,
        remote: String,
        transfer: &Transfer,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let disabled = transfer.disabled;
        if let Some(branch) = transfer.branch.clone() {
            let hint = match &transfer.last_pull {
                Some((strategy, source)) => {
                    let strategy = strategy_label(strategy, cx);
                    let source = source_label(source, cx);
                    t(
                        cx,
                        git::TOOLBAR_PULL_LAST_TOOLTIP,
                        &[
                            ("strategy", Arg::from(strategy.as_str())),
                            ("source", Arg::from(source.as_str())),
                        ],
                    )
                }
                None => t(cx, git::TOOLBAR_PULL_HINT, &[]),
            };
            let (main_remote, main_branch) = (remote.clone(), branch.clone());
            let (menu_remote, menu_branch) = (remote.clone(), branch.clone());
            bar = bar.child(split(
                action_button("pull-button")
                    .variant(ButtonVariant::Toolbar)
                    .size(ButtonSize::Kira)
                    .icon("repo-pull")
                    .label(t(cx, common::ACTION_PULL_LABEL, &[]))
                    .tooltip(tip(hint))
                    .disabled(disabled)
                    .on_press(press(cx, move |this, _, cx| {
                        this.pull(main_remote.clone(), main_branch.clone(), None, cx);
                    })),
                action_button("pull-strategy-trigger")
                    .size(ButtonSize::KiraIcon)
                    .icon("chevron-down")
                    .name(t(cx, git::TOOLBAR_PULL_OPTIONS_ARIA, &[]))
                    .disabled(disabled)
                    .on_press(press(cx, move |this, window, cx| {
                        let (remote, branch) = (menu_remote.clone(), menu_branch.clone());
                        this.open_pull_menu(remote, branch, window, cx);
                    })),
            ));
        }
        let push_hint = t(
            cx,
            git::TOOLBAR_PUSH_TOOLTIP,
            &[("remote", Arg::from(remote.as_str()))],
        );
        let branch = transfer.branch.clone().unwrap_or_default();
        let (main_remote, main_branch) = (remote.clone(), branch.clone());
        bar.child(split(
            action_button("push-button")
                .variant(ButtonVariant::Toolbar)
                .size(ButtonSize::Kira)
                .icon("repo-push")
                .label(t(cx, git::TOOLBAR_PUSH_LABEL, &[]))
                .tooltip(tip(push_hint))
                .disabled(disabled)
                .on_press(press(cx, move |this, _, cx| {
                    let ops = this.session.read(cx).ops.clone();
                    let (remote, branch) = (main_remote.clone(), main_branch.clone());
                    drop(ops.update(cx, |ops, cx| ops.run_push(remote, branch, cx)));
                })),
            action_button("push-overflow-trigger")
                .size(ButtonSize::KiraIcon)
                .icon("chevron-down")
                .name(t(cx, git::TOOLBAR_PUSH_OPTIONS_ARIA, &[]))
                .disabled(disabled)
                .on_press(press(cx, move |this, window, cx| {
                    this.open_push_menu(remote.clone(), branch.clone(), window, cx);
                })),
        ))
    }

    /// The running remote operation, what it says, and its cancel where one can stop it.
    fn remote_progress(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ops = self.session.read(cx).ops.read(cx);
        let kind = ops.active_remote_op()?;
        let progress = ops.remote_progress().cloned();
        let label = match kind {
            "fetch" => common::FETCHING_LOADING,
            "pull" => git::TOOLBAR_PULLING_LOADING,
            "push" => git::TOOLBAR_PUSHING_LOADING,
            "forcePush" => git::TOOLBAR_FORCE_PUSHING_LOADING,
            _ => git::TOOLBAR_DELETING_REMOTE_BRANCH_LOADING,
        };
        let line = match progress {
            None => t(cx, label, &[]),
            Some(progress) => {
                let phase = match progress.percent {
                    None => progress.phase.clone(),
                    Some(percent) => t(
                        cx,
                        common::PROGRESS_PERCENT_LABEL,
                        &[
                            ("label", Arg::from(progress.phase.as_str())),
                            ("percent", Arg::from(percent)),
                        ],
                    ),
                };
                if progress.remote {
                    t(
                        cx,
                        git::TOOLBAR_PROGRESS_REMOTE_STATUS,
                        &[("phase", Arg::from(phase.as_str()))],
                    )
                } else {
                    phase
                }
            }
        };
        // Only fetch, and the fetch of a pull, can be stopped.
        let stuck = match kind {
            "fetch" | "pull" => None,
            "push" => Some(git::TOOLBAR_CANCEL_PUSH_HINT),
            "forcePush" => Some(git::TOOLBAR_CANCEL_FORCE_PUSH_HINT),
            _ => Some(git::TOOLBAR_CANCEL_DELETE_REMOTE_HINT),
        };
        let name = t(cx, stuck.unwrap_or(common::ACTION_CANCEL_LABEL), &[]);
        let row = div()
            .flex()
            .items_center()
            .gap(px(lengths::S_2))
            .text_color(colours::FG_MUTED.hsla())
            .child(spinner(13.0, SpinnerIcon::Loading, None))
            .child(div().max_w(px(260.0)).truncate().child(text(line)))
            .child(
                action_button("remote-cancel")
                    .size(ButtonSize::KiraIcon)
                    .icon("debug-stop")
                    .name(name)
                    .disabled(stuck.is_some())
                    .on_press(press(cx, |this, _, cx| {
                        let ops = this.session.read(cx).ops.clone();
                        ops.update(cx, |ops, cx| ops.cancel_remote(cx)).detach();
                    })),
            );
        Some(mark("remote-progress", row).into_any_element())
    }
}
