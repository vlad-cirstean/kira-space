//! The strip of the header that says where the branch and its base stand against the remote, with
//! Fetch and a fast-forward of the side that is behind.

use std::time::Duration;

use gpui::{
    App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Render,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_git_state::review_request::ReviewRequest;
use kira_i18n::messages::catalog::{common, space};
use kira_i18n::{Arg, Translator, format};
use kira_query::client::{self, Keep};
use kira_query::hub;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::controls::{BadgeVariant, ButtonSize, ButtonVariant, action_button, badge};
use kira_ui::mark::{mark, text};
use kira_ui::overlay::{tooltip, tooltip_card};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::{colours, lengths};
use kira_wire::adewire::{
    BranchArgs, ChangeRequestsResult, RefSync, ReviewSync, ReviewUpdateLocalArgs,
    ReviewWindowTarget,
};
use kira_wire::bridge::{
    ADE_TASK_SERVICE_CHANGE_REQUESTS, ADE_TASK_SERVICE_REVIEW_FETCH, ADE_TASK_SERVICE_REVIEW_SYNC,
    ADE_TASK_SERVICE_REVIEW_UPDATE_LOCAL,
};
use kira_wire::channels::GIT_REPO_CHANGED;

/// Wait after a ref change before reading the facts again.
const SETTLE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy)]
enum Side {
    Branch,
    Base,
}

impl Side {
    fn name(self) -> &'static str {
        match self {
            Self::Branch => "branch",
            Self::Base => "base",
        }
    }
}

pub(crate) struct SyncStrip {
    target: ReviewWindowTarget,
    sync: Option<Query<ReviewSync>>,
    requests: Option<Query<ChangeRequestsResult>>,
    /// The branch's change request as the header reads it, stale after a fetch or an update.
    reviewed: Entity<ReviewRequest>,
    fetching: bool,
    updating: bool,
    error: SharedString,
    settle: Debounce<Self>,
    _subscriptions: Vec<Subscription>,
}

/// Marks the facts stale, so the next read asks the remote state again.
pub(crate) fn read_again(cx: &mut App) {
    client::invalidate(&Prefix::method(ADE_TASK_SERVICE_REVIEW_SYNC), cx);
}

impl SyncStrip {
    pub(crate) fn new(
        target: ReviewWindowTarget,
        reviewed: Entity<ReviewRequest>,
        cx: &mut Context<Self>,
    ) -> Self {
        let args = BranchArgs {
            branch_id: target.branch_id.clone(),
        };
        let sync = Key::new(ADE_TASK_SERVICE_REVIEW_SYNC, &(args,))
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let requests = Key::new(ADE_TASK_SERVICE_CHANGE_REQUESTS, &[])
            .ok()
            .map(|key| Query::new(&key, Keep::Idle, cx));
        let mut subscriptions: Vec<Subscription> = sync.iter().map(|q| q.observe(cx)).collect();
        subscriptions.extend(requests.iter().map(|q| q.observe(cx)));
        let me = cx.weak_entity();
        subscriptions.push(hub::subscribe(GIT_REPO_CHANGED, cx, move |push, cx| {
            let Ok(event) = push.payload else {
                return;
            };
            me.update(cx, |this, cx| {
                if event.kind == "refsChanged" && event.repo_id == this.target.git_repo_id {
                    this.settle.call(cx, |_, cx| read_again(cx));
                }
            })
            .ok();
        }));
        Self {
            target,
            sync,
            requests,
            reviewed,
            fetching: false,
            updating: false,
            error: SharedString::default(),
            settle: Debounce::new(SETTLE),
            _subscriptions: subscriptions,
        }
    }

    fn settled(&mut self, cx: &mut Context<Self>) {
        read_again(cx);
        self.reviewed.update(cx, |reviewed, cx| reviewed.reload(cx));
        cx.notify();
    }

    /// The base shown is the remote's, as fresh as the last fetch.
    pub(super) fn remote_base(&self, cx: &App) -> bool {
        let sync = self.sync.as_ref().and_then(|q| q.state(cx).data);
        sync.is_some_and(|sync| sync.base.state == "remote")
    }

    fn fetch(&mut self, cx: &mut Context<Self>) {
        self.fetching = true;
        self.error = SharedString::default();
        let args = BranchArgs {
            branch_id: self.target.branch_id.clone(),
        };
        let call = client::call(ADE_TASK_SERVICE_REVIEW_FETCH, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.fetching = false;
                this.error = match answer {
                    Ok(result) => result.error.map(|e| e.message.into()).unwrap_or_default(),
                    Err(error) => error.to_string().into(),
                };
                this.settled(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn update_side(&mut self, side: Side, cx: &mut Context<Self>) {
        self.updating = true;
        self.error = SharedString::default();
        let args = ReviewUpdateLocalArgs {
            branch_id: self.target.branch_id.clone(),
            side: side.name().to_owned(),
        };
        let call = client::call(ADE_TASK_SERVICE_REVIEW_UPDATE_LOCAL, (args,), cx);
        cx.spawn(async move |this, cx| {
            let answer = call.wait().await;
            this.update(cx, |this, cx| {
                this.updating = false;
                if let Err(error) = answer {
                    this.error = error.to_string().into();
                }
                this.settled(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn fetch_button(&self, sync: &ReviewSync, cx: &mut Context<Self>) -> impl IntoElement {
        let remote = ("remote", Arg::Text(sync.remote.clone()));
        let tip = match sync.last_fetch_at {
            None => t(cx, space::ADE_REVIEW_SYNC_FETCH_NEVER_TOOLTIP, &[remote]),
            Some(at) => {
                let translator = Translator::new(Clock::locale(cx).clone());
                let ago = format::relative(&translator, at, Clock::now(cx).as_millisecond());
                t(
                    cx,
                    space::ADE_REVIEW_SYNC_FETCH_TOOLTIP,
                    &[remote, ("ago", Arg::Text(ago))],
                )
            }
        };
        let name = t(
            cx,
            common::FETCH_TARGET_TOOLTIP,
            &[("name", Arg::Text(sync.remote.clone()))],
        );
        let press = cx.listener(|this, (): &(), _, cx| this.fetch(cx));
        action_button("ade-review-sync-fetch")
            .variant(ButtonVariant::Title)
            .size(ButtonSize::KiraIcon)
            .icon("refresh")
            .name(name)
            .pending(self.fetching)
            .tooltip(tooltip_card(tip))
            .on_press(move |window, cx| press(&(), window, cx))
    }

    fn update_button(
        &self,
        which: Side,
        side: &RefSync,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut params = vec![
            ("name", Arg::Text(side.name.clone())),
            ("twin", Arg::Text(side.twin.clone())),
        ];
        let message = if side.worktree.is_empty() {
            space::ADE_REVIEW_SYNC_UPDATE_TOOLTIP
        } else {
            params.push(("path", Arg::Text(side.worktree.clone())));
            space::ADE_REVIEW_SYNC_UPDATE_WORKTREE_TOOLTIP
        };
        let tip = t(cx, message, &params);
        let (testid, label) = match which {
            Side::Branch => (
                "ade-review-sync-update-branch",
                space::ADE_REVIEW_SYNC_UPDATE_BRANCH_LABEL,
            ),
            Side::Base => (
                "ade-review-sync-update-base",
                space::ADE_REVIEW_SYNC_UPDATE_BASE_LABEL,
            ),
        };
        let label = t(cx, label, &[("count", Arg::Count(side.behind))]);
        let press = cx.listener(move |this, (): &(), _, cx| this.update_side(which, cx));
        action_button(testid)
            .variant(ButtonVariant::Title)
            .icon("arrow-down")
            .label(label)
            .pending(self.updating)
            .tooltip(tooltip_card(tip))
            .on_press(move |window, cx| press(&(), window, cx))
    }

    /// The line a request's target shows when it is not the base the review follows.
    fn request_base(&self, sync: &ReviewSync, cx: &App) -> Option<(SharedString, SharedString)> {
        let requests = self.requests.as_ref()?.state(cx).data?;
        let request = requests.branches.get(&self.target.branch_id)?;
        if request.state != "open"
            || request.base_ref.is_empty()
            || request.base_ref == sync.base.short
        {
            return None;
        }
        let label = t(
            cx,
            space::ADE_REVIEW_SYNC_PR_BASE_LABEL,
            &[
                ("short", Arg::Text(sync.base.short.clone())),
                ("prBase", Arg::Text(request.base_ref.clone())),
            ],
        );
        let hint = t(
            cx,
            space::ADE_REVIEW_SYNC_PR_BASE_HINT,
            &[("base", Arg::Text(sync.base.name.clone()))],
        );
        Some((label.into(), hint.into()))
    }
}

/// A badge that tells more when the pointer rests on it.
pub(crate) fn hinted(
    testid: &'static str,
    variant: BadgeVariant,
    label: impl Into<SharedString>,
    hint: impl Into<SharedString>,
) -> impl IntoElement {
    let pill = badge(testid).variant(variant).label(label.into());
    hinted_pill(testid, pill, hint)
}

pub(super) fn hinted_pill(
    testid: &'static str,
    pill: impl IntoElement,
    hint: impl Into<SharedString>,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("{testid}-hint")))
        .flex_none()
        .tooltip(tooltip(hint.into(), None))
        .child(pill)
}

fn diverged(testid: &'static str, side: &RefSync, cx: &App) -> impl IntoElement + use<> {
    let hint = t(
        cx,
        space::ADE_REVIEW_SYNC_DIVERGED_HINT,
        &[
            ("name", Arg::Text(side.name.clone())),
            ("twin", Arg::Text(side.twin.clone())),
        ],
    );
    let label = t(cx, space::ADE_REVIEW_SYNC_DIVERGED_STATUS, &[]);
    let pill = badge(testid)
        .variant(BadgeVariant::Warn)
        .attr("sync", "diverged")
        .label(label);
    hinted_pill(testid, pill, hint)
}

impl Render for SyncStrip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(sync) = self.sync.as_ref().and_then(|q| q.state(cx).data).cloned() else {
            return div().into_any_element();
        };
        let mut strip = div()
            .flex()
            .flex_none()
            .items_center()
            .min_w_0()
            .gap(px(lengths::S_3));
        if !sync.remote.is_empty() {
            strip = strip.child(self.fetch_button(&sync, cx));
        }
        if self.fetching {
            strip = strip.child(
                div()
                    .flex_none()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::FG_MUTED.hsla())
                    .child(text(t(cx, common::FETCHING_LOADING, &[]))),
            );
        }
        if sync.branch.state == "behind" {
            strip = strip.child(self.update_button(Side::Branch, &sync.branch, cx));
        }
        if sync.base.state == "behind" {
            strip = strip.child(self.update_button(Side::Base, &sync.base, cx));
        }
        if sync.branch.state == "ahead" {
            let params = [("count", Arg::Count(sync.branch.ahead))];
            let label = t(cx, space::ADE_REVIEW_SYNC_AHEAD_STATUS, &params);
            let pill = badge("ade-review-sync-branch-state").attr("sync", "ahead");
            strip = strip.child(pill.label(label));
        }
        if sync.branch.state == "diverged" {
            strip = strip.child(diverged("ade-review-sync-branch-state", &sync.branch, cx));
        }
        if sync.base.state == "diverged" {
            strip = strip.child(diverged("ade-review-sync-base-state", &sync.base, cx));
        }
        if let Some((label, hint)) = self.request_base(&sync, cx) {
            strip = strip.child(hinted(
                "ade-review-sync-pr-base",
                BadgeVariant::Warn,
                label,
                hint,
            ));
        }
        if !self.error.is_empty() {
            strip = strip.child(mark(
                "ade-review-sync-error",
                div()
                    .min_w_0()
                    .max_w(px(256.0))
                    .truncate()
                    .text_scale(TextSize::Sm)
                    .text_color(colours::ERROR.hsla())
                    .child(text(self.error.clone())),
            ));
        }
        mark("ade-review-sync", strip).into_any_element()
    }
}
