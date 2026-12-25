//! The git operations of one repository: preflight, confirm, run, and what each one says.
//! One runs at a time. Go runs git; nothing here retries a write.

use gpui::{App, AsyncApp, Context, Entity, EventEmitter, Subscription, Task, WeakEntity};
use kira_backend::CallError;
use kira_core::log;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::format::join_sentences;
use kira_i18n::messages::catalog::git;
use kira_wire::channels;
use kira_wire::gitclient::HeadState;
use kira_wire::gitpreflight::{
    self, CheckoutPreflight, InProgressOperation, PullPreflight, PushPreflight,
    StashBranchPreflight, StatusSummary,
};
use kira_wire::gitrpc::{self, RemoteRunParams};
use kira_wire::gitsession::{self, OpRequest, OpResult, RemoteOpResult, RemoteProgress};
use kira_wire::porcelain::StashEntry;

use crate::client::GitWindow;
use crate::notice::{
    FailureNotice, OpAction, OpFailure, auto_fetch_stopped, failure_announcement, failure_notice,
    say, short_target, stash_label, stash_ref,
};
use crate::operation::can_run_op;
use crate::refs::Refs;
use crate::repo_settings::RepoSettings;
use crate::scope::{Done, finish, on_repo_changed, on_repo_event, request};

/// The one question an operation may wait on.
struct Slot<P, R> {
    pending: Option<P>,
    answer: Option<async_channel::Sender<R>>,
}

impl<P, R> Default for Slot<P, R> {
    fn default() -> Self {
        Self {
            pending: None,
            answer: None,
        }
    }
}

impl<P, R> Slot<P, R> {
    fn ask(&mut self, value: P) -> async_channel::Receiver<R> {
        let (answer, answered) = async_channel::bounded(1);
        self.pending = Some(value);
        self.answer = Some(answer);
        answered
    }

    fn resolve(&mut self, result: R) {
        self.pending = None;
        if let Some(answer) = self.answer.take() {
            answer.try_send(result).ok();
        }
    }

    /// Ends the wait unanswered.
    fn abandon(&mut self) {
        self.pending = None;
        self.answer = None;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckoutMode {
    Switch,
    Detach,
}

impl CheckoutMode {
    fn wire(self) -> &'static str {
        match self {
            Self::Switch => "switch",
            Self::Detach => "detach",
        }
    }
}

/// How a blocked checkout goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckoutRoute {
    Discard,
    StashAndCarry,
}

/// The confirmed kind of a force push.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForcePushRoute {
    /// Without the lease.
    pub plain: bool,
    pub confirm_token: Option<String>,
}

#[derive(Clone, Debug)]
pub struct PendingForcePush {
    pub remote: String,
    pub branch: String,
    pub preflight: PushPreflight,
}

/// Offered after a switch to a branch that is behind.
#[derive(Clone, Debug)]
pub struct PostCheckoutPull {
    pub branch: String,
    pub remote: String,
    pub upstream_short_name: String,
    pub behind: i64,
}

#[derive(Clone, Debug, Default)]
pub struct StashPush {
    pub message: Option<String>,
    pub include_untracked: bool,
    pub keep_index: bool,
    pub paths: Vec<String>,
}

/// Something was said; the view announces `Ops::announcement`.
pub struct Announced;

pub struct Ops {
    window: Entity<GitWindow>,
    refs: Entity<Refs>,
    settings: Entity<RepoSettings>,
    repo_id: Option<String>,
    busy: bool,
    status: Option<StatusSummary>,
    auto_fetch: Option<gitpreflight::AutoFetchStatus>,
    last_failure: Option<FailureNotice>,
    /// Counts failures, so a repeat of a dismissed one is told apart.
    failures: u64,
    announcement: String,
    checkout: Slot<CheckoutPreflight, CheckoutRoute>,
    force_push: Slot<PendingForcePush, ForcePushRoute>,
    pull: Slot<PullPreflight, ()>,
    post_checkout_pull: Slot<PostCheckoutPull, ()>,
    active_remote_op: Option<&'static str>,
    remote_progress: Option<RemoteProgress>,
    pull_strategy: Option<(gitpreflight::PullStrategy, gitpreflight::PullStrategySource)>,
    reading_status: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Announced> for Ops {}

/// The remote the upstream `refs/remotes/<remote>/...` belongs to.
pub fn remote_from_upstream_ref(upstream: &str) -> Option<&str> {
    let (remote, _) = upstream.strip_prefix("refs/remotes/")?.split_once('/')?;
    (!remote.is_empty()).then_some(remote)
}

fn op_failure(error: Option<gitsession::OpError>) -> Option<OpFailure> {
    error.map(|e| OpFailure {
        kind: e.kind,
        message: e.message,
        remote_message: None,
    })
}

fn remote_failure(error: Option<gitsession::RemoteOpError>) -> Option<OpFailure> {
    error.map(|e| OpFailure {
        kind: e.kind,
        message: e.message,
        remote_message: e.remote_message,
    })
}

fn unknown(message: String) -> OpFailure {
    OpFailure {
        kind: "Unknown".into(),
        message,
        remote_message: None,
    }
}

fn error_text(error: &CallError) -> String {
    match error {
        CallError::Remote(error) => error.message.clone(),
        other => other.to_string(),
    }
}

/// What both result shapes say about the repository afterwards.
struct After {
    ok: bool,
    error: Option<OpFailure>,
    head: HeadState,
    in_progress: Option<InProgressOperation>,
}

impl From<OpResult> for After {
    fn from(r: OpResult) -> Self {
        Self {
            ok: r.ok,
            error: op_failure(r.error),
            head: r.head,
            in_progress: r.in_progress,
        }
    }
}

impl From<RemoteOpResult> for After {
    fn from(r: RemoteOpResult) -> Self {
        Self {
            ok: r.ok,
            error: remote_failure(r.error),
            head: r.head,
            in_progress: r.in_progress,
        }
    }
}

type Announce = Box<dyn FnOnce(&App) -> String>;

/// One flow's hold on the entity: it keeps the repository it started on.
#[derive(Clone)]
struct Flow {
    ops: WeakEntity<Ops>,
    /// Weak: an operation still waiting must not keep the window's state alive.
    window: WeakEntity<GitWindow>,
    repo_id: String,
}

impl Flow {
    fn window(&self) -> Result<Entity<GitWindow>, CallError> {
        let gone = || CallError::Encode("the window closed".into());
        self.window.upgrade().ok_or_else(gone)
    }

    fn update<R>(
        &self,
        cx: &mut AsyncApp,
        f: impl FnOnce(&mut Ops, &mut Context<Ops>) -> R,
    ) -> Option<R> {
        self.ops.update(cx, f).ok()
    }

    fn current(&self, cx: &mut AsyncApp) -> bool {
        self.update(cx, |ops, _| ops.repo_id.as_deref() == Some(&self.repo_id))
            .unwrap_or(false)
    }

    /// Takes the busy flag; false when another operation holds it.
    fn take_busy(&self, cx: &mut AsyncApp) -> bool {
        self.update(cx, |ops, cx| {
            let free = !ops.busy;
            ops.busy = true;
            cx.notify();
            free
        })
        .unwrap_or(false)
    }

    fn release(&self, cx: &mut AsyncApp) {
        self.update(cx, |ops, cx| {
            ops.busy = false;
            ops.active_remote_op = None;
            ops.remote_progress = None;
            cx.notify();
        });
    }

    async fn op(&self, op: OpRequest, cx: &mut AsyncApp) -> Result<OpResult, CallError> {
        let params = gitrpc::OpRunParams {
            repo_id: self.repo_id.clone(),
            op,
        };
        request!(self.window()?, GIT_SERVICE_OP_RUN, GitOpRunArgs, params, cx).await
    }

    async fn remote(
        &self,
        params: RemoteRunParams,
        cx: &mut AsyncApp,
    ) -> Result<RemoteOpResult, CallError> {
        request!(
            self.window()?,
            GIT_SERVICE_REMOTE_RUN,
            GitRemoteRunArgs,
            params,
            cx
        )
        .await
    }

    async fn stashes(&self, cx: &mut AsyncApp) -> Result<Vec<StashEntry>, CallError> {
        let params = gitrpc::StashListParams {
            repo_id: self.repo_id.clone(),
        };
        request!(
            self.window()?,
            GIT_SERVICE_STASH_LIST,
            GitStashListArgs,
            params,
            cx
        )
        .await
        .map(|listed| listed.entries)
    }

    async fn pull_preflight(
        &self,
        branch: String,
        cx: &mut AsyncApp,
    ) -> Result<PullPreflight, CallError> {
        let params = gitrpc::RemotePullPreflightParams {
            repo_id: self.repo_id.clone(),
            branch,
        };
        request!(
            self.window()?,
            GIT_SERVICE_REMOTE_PULL_PREFLIGHT,
            GitRemotePullPreflightArgs,
            params,
            cx
        )
        .await
    }

    async fn push_preflight(
        &self,
        branch: String,
        remote: String,
        cx: &mut AsyncApp,
    ) -> Result<PushPreflight, CallError> {
        let params = gitrpc::RemotePushPreflightParams {
            repo_id: self.repo_id.clone(),
            branch,
            remote,
        };
        request!(
            self.window()?,
            GIT_SERVICE_REMOTE_PUSH_PREFLIGHT,
            GitRemotePushPreflightArgs,
            params,
            cx
        )
        .await
    }

    fn say(&self, cx: &mut AsyncApp, text: impl FnOnce(&App) -> String) {
        self.update(cx, |ops, cx| {
            let text = text(cx);
            ops.announce(text, cx);
        });
    }

    fn fail(
        &self,
        cx: &mut AsyncApp,
        action: OpAction,
        error: Option<OpFailure>,
        logged: bool,
        stashed: bool,
    ) {
        self.update(cx, |ops, cx| {
            ops.fail(action, error.as_ref(), logged, stashed, cx);
        });
    }

    fn rejected(&self, cx: &mut AsyncApp, action: OpAction, error: &CallError, stashed: bool) {
        self.update(cx, |ops, cx| ops.rejected(action, error, stashed, cx));
    }

    fn apply(&self, cx: &mut AsyncApp, after: &After) {
        let repo_id = &self.repo_id;
        self.update(cx, |ops, cx| {
            if ops.repo_id.as_ref() == Some(repo_id) {
                ops.apply(after, cx);
            }
        });
    }

    /// Stashes, runs `middle`, and brings the changes back when `middle` succeeded.
    async fn stash_and_carry(
        &self,
        middle: Middle,
        action: OpAction,
        done: impl Fn(&App) -> String,
        cx: &mut AsyncApp,
    ) -> Result<(), CallError> {
        let before = self.stashes(cx).await?.len();
        let push = After::from(self.op(stash_push_op(StashPush::default()), cx).await?);
        self.apply(cx, &push);
        if !push.ok {
            self.fail(cx, OpAction::Stash, push.error, true, false);
            return Ok(());
        }
        let ran = match middle {
            Middle::Op(op) => self.op(op, cx).await.map(After::from),
            Middle::Remote(params) => self.remote(params, cx).await.map(After::from),
        };
        let middle = match ran {
            Ok(after) => after,
            Err(error) => {
                self.rejected(cx, action, &error, true);
                return Ok(());
            }
        };
        self.apply(cx, &middle);
        if !middle.ok {
            self.fail(cx, action, middle.error, true, true);
            return Ok(());
        }
        let entries = self.stashes(cx).await?;
        let count = entries.len();
        // Nothing was stashed: what is on top is the user's own.
        let Some(top) = entries.into_iter().next().filter(|_| count > before) else {
            self.say(cx, done);
            return Ok(());
        };
        let pop = |restore_index| OpRequest {
            kind: "stashPop".into(),
            sha: top.sha.clone(),
            index: top.index,
            restore_index,
            ..OpRequest::default()
        };
        let mut popped = After::from(self.op(pop(true), cx).await?);
        let mut index_dropped = false;
        if !popped.ok
            && popped
                .error
                .as_ref()
                .is_some_and(|e| e.kind == "StashIndexConflict")
        {
            popped = After::from(self.op(pop(false), cx).await?);
            index_dropped = popped.ok;
        }
        self.apply(cx, &popped);
        if !popped.ok {
            self.fail(cx, OpAction::StashPop, popped.error, true, false);
        } else if index_dropped {
            self.say(cx, |cx| {
                let done = done(cx);
                t(
                    cx,
                    git::OP_STASH_INDEX_NOT_RESTORED_BODY,
                    &[("done", Arg::Text(done))],
                )
            });
        } else {
            self.say(cx, done);
        }
        Ok(())
    }

    /// One remote operation under the busy flag, its progress shown.
    async fn run_remote(
        &self,
        kind: &'static str,
        params: RemoteRunParams,
        announce: Announce,
        action: OpAction,
        cx: &mut AsyncApp,
    ) {
        if self.take_busy(cx) {
            self.run_held(kind, params, announce, action, cx).await;
        }
    }

    /// `run_remote` for a caller that already holds the busy flag.
    async fn run_held(
        &self,
        kind: &'static str,
        params: RemoteRunParams,
        announce: Announce,
        action: OpAction,
        cx: &mut AsyncApp,
    ) {
        self.update(cx, |ops, _| {
            ops.active_remote_op = Some(kind);
            ops.remote_progress = None;
        });
        match self.remote(params, cx).await {
            Ok(result) => {
                if self.current(cx) {
                    let after = After::from(result);
                    self.apply(cx, &after);
                    if after.ok {
                        self.say(cx, announce);
                    } else {
                        self.fail(cx, action, after.error, true, false);
                    }
                }
            }
            Err(error) => self.rejected(cx, action, &error, false),
        }
        self.release(cx);
    }
}

enum Middle {
    Op(OpRequest),
    Remote(RemoteRunParams),
}

fn stash_push_op(push: StashPush) -> OpRequest {
    OpRequest {
        kind: "stashPush".into(),
        message: push.message,
        include_untracked: push.include_untracked,
        keep_index: push.keep_index,
        paths: push.paths,
        ..OpRequest::default()
    }
}

fn remote_params(repo_id: &str, kind: &str, remote: &str) -> RemoteRunParams {
    RemoteRunParams {
        repo_id: repo_id.to_owned(),
        kind: kind.to_owned(),
        remote: remote.to_owned(),
        ..RemoteRunParams::default()
    }
}

/// The checkout the preflight's routes allow without asking: `(mode, auto_stash)`.
fn auto_route(
    preflight: &CheckoutPreflight,
    requested: CheckoutMode,
    auto_stash_setting: bool,
) -> Option<(CheckoutMode, bool)> {
    if preflight.verdict != "blocked"
        || preflight
            .blockers
            .iter()
            .any(|b| b.kind == "inProgressOperation")
    {
        return None;
    }
    let has = |route: &str| preflight.routes.iter().any(|r| r == route);
    match (has("detachHere"), has("autoStash")) {
        (true, auto_stash) => Some((CheckoutMode::Detach, auto_stash)),
        (false, true) if auto_stash_setting => Some((requested, true)),
        _ => None,
    }
}

fn blocked_path_count(preflight: &CheckoutPreflight) -> usize {
    preflight
        .blockers
        .iter()
        .filter(|b| b.kind == "blockedByTracked" || b.kind == "blockedByUntracked")
        .map(|b| b.paths.len())
        .sum()
}

fn checkout_announcement(cx: &App, preflight: &CheckoutPreflight, target: &str) -> String {
    let short = short_target(target);
    let place = if preflight.detaches {
        t(
            cx,
            git::OP_DETACHED_TARGET_LABEL,
            &[("target", short.into())],
        )
    } else {
        short.to_owned()
    };
    if preflight.verdict == "cleanCarry" {
        let count = i64::try_from(preflight.carried.len()).unwrap_or(i64::MAX);
        return t(
            cx,
            git::OP_CHECKOUT_CARRIED_ANNOUNCE,
            &[("where", Arg::Text(place)), ("count", Arg::Count(count))],
        );
    }
    t(
        cx,
        git::OP_CHECKOUT_ANNOUNCE,
        &[("where", Arg::Text(place))],
    )
}

impl Ops {
    pub fn new(
        window: Entity<GitWindow>,
        refs: Entity<Refs>,
        settings: Entity<RepoSettings>,
        cx: &mut Context<Self>,
    ) -> Self {
        let changed = on_repo_changed(
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |this, kind, cx| {
                if kind != "changeRequestsChanged" {
                    this.refresh_status(cx);
                }
            },
        );
        let progress = on_repo_event(
            channels::GIT_REMOTE_PROGRESS,
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |event| &event.repo_id,
            |this, event, cx| {
                if this.active_remote_op.is_some() {
                    this.remote_progress = Some(event);
                    cx.notify();
                }
            },
            // Older progress would show as current; the next event brings it back.
            |this, cx| {
                if this.remote_progress.take().is_some() {
                    cx.notify();
                }
            },
        );
        let auto_fetch = on_repo_event(
            channels::GIT_AUTO_FETCH_CHANGED,
            cx,
            |this: &Self| this.repo_id.as_deref(),
            |event| &event.repo_id,
            |this, event, cx| this.set_auto_fetch(event.auto_fetch, cx),
            Self::refresh_status,
        );
        Self {
            window,
            refs,
            settings,
            repo_id: None,
            busy: false,
            status: None,
            auto_fetch: None,
            last_failure: None,
            failures: 0,
            announcement: String::new(),
            checkout: Slot::default(),
            force_push: Slot::default(),
            pull: Slot::default(),
            post_checkout_pull: Slot::default(),
            active_remote_op: None,
            remote_progress: None,
            pull_strategy: None,
            reading_status: None,
            _subscriptions: [changed, progress, auto_fetch],
        }
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn status(&self) -> Option<&StatusSummary> {
        self.status.as_ref()
    }

    pub fn auto_fetch(&self) -> Option<&gitpreflight::AutoFetchStatus> {
        self.auto_fetch.as_ref()
    }

    pub fn failures(&self) -> u64 {
        self.failures
    }

    pub fn last_failure(&self) -> Option<&FailureNotice> {
        self.last_failure.as_ref()
    }

    pub fn announcement(&self) -> &str {
        &self.announcement
    }

    pub fn pending_checkout(&self) -> Option<&CheckoutPreflight> {
        self.checkout.pending.as_ref()
    }

    pub fn pending_force_push(&self) -> Option<&PendingForcePush> {
        self.force_push.pending.as_ref()
    }

    pub fn pending_pull(&self) -> Option<&PullPreflight> {
        self.pull.pending.as_ref()
    }

    pub fn pending_post_checkout_pull(&self) -> Option<&PostCheckoutPull> {
        self.post_checkout_pull.pending.as_ref()
    }

    pub fn active_remote_op(&self) -> Option<&'static str> {
        self.active_remote_op
    }

    pub fn remote_progress(&self) -> Option<&RemoteProgress> {
        self.remote_progress.as_ref()
    }

    pub fn pull_strategy(
        &self,
    ) -> Option<&(gitpreflight::PullStrategy, gitpreflight::PullStrategySource)> {
        self.pull_strategy.as_ref()
    }

    pub fn can_run(&self, kind: &str) -> bool {
        let in_progress = self.status.as_ref().and_then(|s| s.in_progress.as_ref());
        can_run_op(in_progress, kind)
    }

    pub fn set_repo_id(&mut self, repo_id: Option<String>, cx: &mut Context<Self>) {
        self.repo_id = repo_id;
        self.active_remote_op = None;
        self.remote_progress = None;
        self.pull_strategy = None;
        // A question about the old repository is never answered.
        self.checkout.abandon();
        self.force_push.abandon();
        self.pull.abandon();
        self.post_checkout_pull.abandon();
        self.auto_fetch = None;
        self.last_failure = None;
        if self.repo_id.is_none() {
            self.status = None;
            self.reading_status = None;
        } else {
            self.refresh_status(cx);
        }
        cx.notify();
    }

    pub fn refresh_status(&mut self, cx: &mut Context<Self>) {
        let Some(repo_id) = self.repo_id.clone() else {
            return;
        };
        let call = request!(
            self.window,
            GIT_SERVICE_STATUS_GET,
            GitStatusGetArgs,
            gitrpc::StatusGetParams { repo_id },
            cx
        );
        self.reading_status = Some(cx.spawn(async move |this, cx| match call.await {
            Ok(status) => {
                this.update(cx, |this, cx| {
                    let auto_fetch = status.auto_fetch.clone();
                    this.status = Some(status);
                    this.set_auto_fetch(auto_fetch, cx);
                })
                .ok();
            }
            Err(error) => log::warn("gitOps", "status.get failed", Some(&error)),
        }));
    }

    fn set_auto_fetch(
        &mut self,
        next: Option<gitpreflight::AutoFetchStatus>,
        cx: &mut Context<Self>,
    ) {
        let stopped = self.auto_fetch.is_none();
        self.auto_fetch = next;
        if let Some(next) = self.auto_fetch.as_ref().filter(|_| stopped) {
            let text = auto_fetch_stopped(cx, &next.kind);
            self.announce(text, cx);
        }
        cx.notify();
    }

    fn announce(&mut self, text: String, cx: &mut Context<Self>) {
        self.announcement = text;
        cx.emit(Announced);
        cx.notify();
    }

    fn fail(
        &mut self,
        action: OpAction,
        error: Option<&OpFailure>,
        logged: bool,
        stashed: bool,
        cx: &mut Context<Self>,
    ) {
        let mut text = failure_announcement(cx, action, error);
        if stashed {
            text = join_sentences(&[&text, &say(cx, git::OP_STASHED_NOTE_BODY)]);
        }
        self.announce(text, cx);
        self.note_failure(action, error, logged, cx);
    }

    fn note_failure(
        &mut self,
        action: OpAction,
        error: Option<&OpFailure>,
        logged: bool,
        cx: &mut Context<Self>,
    ) {
        if error.is_some_and(|e| e.kind == "Cancelled") {
            return;
        }
        self.failures += 1;
        self.last_failure = Some(failure_notice(cx, action, error, logged));
        cx.notify();
    }

    fn rejected(
        &mut self,
        action: OpAction,
        error: &CallError,
        stashed: bool,
        cx: &mut Context<Self>,
    ) {
        if matches!(error, CallError::Remote(e) if e.code == "cancelled") {
            return;
        }
        let failure = unknown(error_text(error));
        self.fail(action, Some(&failure), false, stashed, cx);
    }

    fn apply(&mut self, after: &After, cx: &mut Context<Self>) {
        if after.ok {
            self.last_failure = None;
        }
        self.refs
            .update(cx, |refs, cx| refs.apply_head(after.head.clone(), cx));
        let status = self.status.get_or_insert_with(|| StatusSummary {
            is_clean: true,
            ..StatusSummary::default()
        });
        status.head = gitpreflight::HeadState {
            kind: after.head.kind.clone(),
            name: after.head.name.clone(),
            sha: after.head.sha.clone(),
        };
        status.in_progress = after.in_progress.clone();
        cx.notify();
    }

    fn flow(&self, cx: &mut Context<Self>) -> Option<Flow> {
        Some(Flow {
            ops: cx.weak_entity(),
            window: self.window.downgrade(),
            repo_id: self.repo_id.clone()?,
        })
    }

    fn failed_result(&self, message: String, cx: &App) -> OpResult {
        OpResult {
            ok: false,
            error: Some(gitsession::OpError {
                kind: "Unknown".into(),
                message,
            }),
            head: self
                .refs
                .read(cx)
                .head()
                .cloned()
                .unwrap_or_else(|| HeadState {
                    kind: "unborn".into(),
                    ..HeadState::default()
                }),
            in_progress: self.status.as_ref().and_then(|s| s.in_progress.clone()),
        }
    }

    /// The flow of an operation that starts busy, or nothing while another runs.
    fn hold_busy(&mut self, cx: &mut Context<Self>) -> Option<Flow> {
        let flow = self.flow(cx).filter(|_| !self.busy)?;
        self.busy = true;
        cx.notify();
        Some(flow)
    }

    /// The flow for a write with a result, or the result saying why it does not start.
    fn start(&mut self, action: OpAction, cx: &mut Context<Self>) -> Result<Flow, Box<OpResult>> {
        let Some(flow) = self.flow(cx) else {
            let message = say(cx, git::OP_NO_REPOSITORY_ERROR);
            return Err(Box::new(self.failed_result(message, cx)));
        };
        if self.busy {
            let busy = say(cx, git::OP_BUSY_ERROR);
            let title = failure_announcement(cx, action, None);
            self.announce(join_sentences(&[&title, &busy]), cx);
            return Err(Box::new(self.failed_result(busy, cx)));
        }
        self.busy = true;
        cx.notify();
        Ok(flow)
    }

    fn run_simple(
        &mut self,
        op: OpRequest,
        action: OpAction,
        announce: impl FnOnce(&App) -> String + 'static,
        cx: &mut Context<Self>,
    ) -> Done<OpResult> {
        self.run_started(action, cx, async move |flow, cx| {
            let result = flow.op(op, cx).await?;
            let after = After::from(result.clone());
            flow.apply(cx, &after);
            if after.ok {
                flow.say(cx, announce);
            } else {
                flow.fail(cx, action, after.error, true, false);
            }
            Ok(result)
        })
    }

    /// Runs a write that answers with a result; a rejected call answers with a failed one.
    fn run_started(
        &mut self,
        action: OpAction,
        cx: &mut Context<Self>,
        run: impl AsyncFnOnce(&Flow, &mut AsyncApp) -> Result<OpResult, CallError> + 'static,
    ) -> Done<OpResult> {
        let flow = match self.start(action, cx) {
            Ok(flow) => flow,
            Err(result) => return finish(Task::ready(*result), cx),
        };
        let task = cx.spawn(async move |_, cx| {
            let result = match run(&flow, cx).await {
                Ok(result) => result,
                Err(error) => {
                    flow.rejected(cx, action, &error, false);
                    flow.update(cx, |ops, cx| ops.failed_result(error_text(&error), cx))
                        .unwrap_or_default()
                }
            };
            flow.release(cx);
            result
        });
        finish(task, cx)
    }

    pub fn resolve_checkout(&mut self, route: Option<CheckoutRoute>, cx: &mut Context<Self>) {
        match route {
            Some(route) => self.checkout.resolve(route),
            None => self.checkout.abandon(),
        }
        cx.notify();
    }

    pub fn resolve_force_push(&mut self, route: Option<ForcePushRoute>, cx: &mut Context<Self>) {
        match route {
            Some(route) => self.force_push.resolve(route),
            None => self.force_push.abandon(),
        }
        cx.notify();
    }

    pub fn resolve_pull(&mut self, proceed: bool, cx: &mut Context<Self>) {
        if proceed {
            self.pull.resolve(());
        } else {
            self.pull.abandon();
        }
        cx.notify();
    }

    pub fn resolve_post_checkout_pull(&mut self, proceed: bool, cx: &mut Context<Self>) {
        if proceed {
            self.post_checkout_pull.resolve(());
        } else {
            self.post_checkout_pull.abandon();
        }
        cx.notify();
    }

    pub fn run_checkout(
        &mut self,
        target: String,
        mode: CheckoutMode,
        cx: &mut Context<Self>,
    ) -> Done<()> {
        let flow = self.hold_busy(cx);
        let track = self
            .refs
            .read(cx)
            .branch(&target)
            .map(|row| row.track.clone());
        let task = cx.spawn(async move |_, cx| {
            let Some(flow) = flow else {
                return;
            };
            let landed = checkout(&flow, &target, mode, cx).await;
            let landed = match landed {
                Ok(landed) => landed,
                Err(error) => {
                    flow.rejected(cx, OpAction::Checkout, &error, false);
                    false
                }
            };
            flow.release(cx);
            if landed {
                offer_pull(&flow, target, track, cx).await;
            }
        });
        finish(task, cx)
    }

    pub fn run_stash_push(&mut self, push: StashPush, cx: &mut Context<Self>) -> Done<OpResult> {
        self.run_started(OpAction::Stash, cx, async move |flow, cx| {
            stash_push(flow, push, cx).await
        })
    }

    pub fn run_stash_apply(
        &mut self,
        entry: StashEntry,
        restore_index: bool,
        cx: &mut Context<Self>,
    ) -> Done<Option<OpResult>> {
        let op = OpRequest {
            kind: "stashApply".into(),
            sha: entry.sha.clone(),
            restore_index,
            ..OpRequest::default()
        };
        self.stash_pop_like(op, OpAction::StashApply, entry, cx)
    }

    pub fn run_stash_pop(
        &mut self,
        entry: StashEntry,
        restore_index: bool,
        cx: &mut Context<Self>,
    ) -> Done<Option<OpResult>> {
        let op = OpRequest {
            kind: "stashPop".into(),
            sha: entry.sha.clone(),
            index: entry.index,
            restore_index,
            ..OpRequest::default()
        };
        self.stash_pop_like(op, OpAction::StashPop, entry, cx)
    }

    fn stash_pop_like(
        &mut self,
        op: OpRequest,
        action: OpAction,
        entry: StashEntry,
        cx: &mut Context<Self>,
    ) -> Done<Option<OpResult>> {
        let flow = self.hold_busy(cx);
        let task = cx.spawn(async move |_, cx| {
            let flow = flow?;
            let result = match flow.op(op, cx).await {
                Ok(result) => {
                    let after = After::from(result.clone());
                    flow.apply(cx, &after);
                    flow.update(cx, |ops, cx| {
                        let text = ops.stash_announcement(action, &entry, &after, cx);
                        ops.announce(text, cx);
                        if !after.ok {
                            ops.note_failure(action, after.error.as_ref(), true, cx);
                        }
                    });
                    Some(result)
                }
                Err(error) => {
                    flow.rejected(cx, action, &error, false);
                    None
                }
            };
            flow.release(cx);
            result
        });
        finish(task, cx)
    }

    fn stash_announcement(
        &self,
        action: OpAction,
        entry: &StashEntry,
        after: &After,
        cx: &App,
    ) -> String {
        if !after.ok {
            return failure_announcement(cx, action, after.error.as_ref());
        }
        let applied = action == OpAction::StashApply;
        let label = Arg::from(stash_label(entry));
        let current = self.refs.read(cx).current_branch_name();
        match crate::notice::origin_label(entry, current) {
            None => t(
                cx,
                if applied {
                    git::OP_APPLIED_ANNOUNCE
                } else {
                    git::OP_POPPED_ANNOUNCE
                },
                &[("label", label)],
            ),
            Some(origin) => t(
                cx,
                if applied {
                    git::OP_APPLIED_FROM_ANNOUNCE
                } else {
                    git::OP_POPPED_FROM_ANNOUNCE
                },
                &[("label", label), ("origin", origin.into())],
            ),
        }
    }

    pub fn run_stash_drop(&mut self, entry: StashEntry, cx: &mut Context<Self>) -> Done<OpResult> {
        let op = OpRequest {
            kind: "stashDrop".into(),
            sha: entry.sha.clone(),
            index: entry.index,
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::DropStash,
            move |cx| {
                t(
                    cx,
                    git::OP_DROP_STASH_BODY,
                    &[
                        ("ref", Arg::Text(stash_ref(entry.index))),
                        ("message", entry.message.as_str().into()),
                    ],
                )
            },
            cx,
        )
    }

    pub fn preview_stash_branch(
        &mut self,
        entry: &StashEntry,
        name: String,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<StashBranchPreflight, CallError>>> {
        let params = gitrpc::PreflightStashBranchParams {
            repo_id: self.repo_id.clone()?,
            sha: entry.sha.clone(),
            branch: name,
        };
        Some(request!(
            self.window,
            GIT_SERVICE_PREFLIGHT_STASH_BRANCH,
            GitPreflightStashBranchArgs,
            params,
            cx
        ))
    }

    pub fn run_stash_branch(
        &mut self,
        entry: StashEntry,
        name: String,
        cx: &mut Context<Self>,
    ) -> Done<OpResult> {
        let op = OpRequest {
            kind: "stashBranch".into(),
            branch: name.clone(),
            sha: entry.sha.clone(),
            index: entry.index,
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::StashBranch,
            move |cx| {
                t(
                    cx,
                    git::OP_STASH_BRANCH_ANNOUNCE,
                    &[
                        ("name", name.as_str().into()),
                        ("label", stash_label(&entry).into()),
                    ],
                )
            },
            cx,
        )
    }

    /// `op` is a `worktreeAdd` request with `path`, `mode`, `branch` and `start_point`.
    pub fn run_worktree_add(&mut self, op: OpRequest, cx: &mut Context<Self>) -> Done<OpResult> {
        let path = op.path.clone();
        let op = OpRequest {
            kind: "worktreeAdd".into(),
            ..op
        };
        self.run_simple(
            op,
            OpAction::CreateWorktree,
            move |cx| {
                t(
                    cx,
                    git::OP_CREATE_WORKTREE_ANNOUNCE,
                    &[("path", path.as_str().into())],
                )
            },
            cx,
        )
    }

    /// Forced only with the token the remove preflight gave.
    pub fn run_worktree_remove(
        &mut self,
        path: String,
        confirm_token: Option<String>,
        cx: &mut Context<Self>,
    ) -> Done<OpResult> {
        let op = OpRequest {
            kind: "worktreeRemove".into(),
            path: path.clone(),
            force: confirm_token.is_some(),
            confirm_token,
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::RemoveWorktree,
            move |cx| {
                t(
                    cx,
                    git::OP_REMOVE_WORKTREE_ANNOUNCE,
                    &[("path", path.as_str().into())],
                )
            },
            cx,
        )
    }

    pub fn branch_create(
        &mut self,
        name: String,
        start_point: String,
        checkout: bool,
        track: Option<String>,
        cx: &mut Context<Self>,
    ) -> Done<OpResult> {
        let op = OpRequest {
            kind: "branchCreate".into(),
            name: name.clone(),
            start_point,
            checkout,
            track,
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::CreateBranch,
            move |cx| {
                t(
                    cx,
                    git::OP_CREATE_BRANCH_ANNOUNCE,
                    &[("name", name.as_str().into())],
                )
            },
            cx,
        )
    }

    pub fn branch_delete(
        &mut self,
        name: String,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Done<OpResult> {
        let op = OpRequest {
            kind: "branchDelete".into(),
            name: name.clone(),
            force,
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::DeleteBranch,
            move |cx| {
                t(
                    cx,
                    git::OP_DELETE_BRANCH_ANNOUNCE,
                    &[("name", name.as_str().into())],
                )
            },
            cx,
        )
    }

    pub fn branch_rename(
        &mut self,
        from: String,
        to: String,
        cx: &mut Context<Self>,
    ) -> Done<OpResult> {
        let op = OpRequest {
            kind: "branchRename".into(),
            from: from.clone(),
            to: to.clone(),
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::RenameBranch,
            move |cx| {
                t(
                    cx,
                    git::OP_RENAME_BRANCH_ANNOUNCE,
                    &[("from", from.as_str().into()), ("to", to.as_str().into())],
                )
            },
            cx,
        )
    }

    pub fn tag_create(
        &mut self,
        name: String,
        target: String,
        message: Option<String>,
        force: bool,
        cx: &mut Context<Self>,
    ) -> Done<OpResult> {
        let op = OpRequest {
            kind: "tagCreate".into(),
            name: name.clone(),
            target,
            message,
            force,
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::CreateTag,
            move |cx| {
                t(
                    cx,
                    git::OP_CREATE_TAG_ANNOUNCE,
                    &[("name", name.as_str().into())],
                )
            },
            cx,
        )
    }

    pub fn tag_delete(&mut self, name: String, cx: &mut Context<Self>) -> Done<OpResult> {
        let op = OpRequest {
            kind: "tagDelete".into(),
            name: name.clone(),
            ..OpRequest::default()
        };
        self.run_simple(
            op,
            OpAction::DeleteTag,
            move |cx| {
                t(
                    cx,
                    git::OP_DELETE_TAG_ANNOUNCE,
                    &[("name", name.as_str().into())],
                )
            },
            cx,
        )
    }

    pub fn preview_pull_strategy(
        &mut self,
        branch: String,
        cx: &mut Context<Self>,
    ) -> Option<Task<Result<PullPreflight, CallError>>> {
        let flow = self.flow(cx)?;
        Some(cx.spawn(async move |_, cx| flow.pull_preflight(branch, cx).await))
    }

    pub fn run_fetch(&mut self, remote: String, cx: &mut Context<Self>) -> Done<()> {
        let flow = self.hold_busy(cx);
        let task = cx.spawn(async move |_, cx| {
            let Some(flow) = flow else {
                return;
            };
            let params = RemoteRunParams {
                prune: true,
                ..remote_params(&flow.repo_id, "fetch", &remote)
            };
            let announce: Announce = Box::new(move |cx| {
                t(
                    cx,
                    git::OP_FETCHED_ANNOUNCE,
                    &[("remote", remote.as_str().into())],
                )
            });
            flow.run_held("fetch", params, announce, OpAction::Fetch, cx)
                .await;
        });
        finish(task, cx)
    }

    pub fn run_pull(
        &mut self,
        remote: String,
        branch: String,
        strategy: Option<gitpreflight::PullStrategy>,
        cx: &mut Context<Self>,
    ) -> Done<()> {
        self.run_transfer(OpAction::Pull, cx, async move |flow, cx| {
            pull(flow, remote, branch, strategy, cx).await
        })
    }

    pub fn run_push(&mut self, remote: String, branch: String, cx: &mut Context<Self>) -> Done<()> {
        self.run_push_like(OpAction::Push, remote, branch, cx, push)
    }

    /// Always asks first; the push carries the tip the question showed.
    pub fn run_force_push(
        &mut self,
        remote: String,
        branch: String,
        cx: &mut Context<Self>,
    ) -> Done<()> {
        self.run_push_like(OpAction::ForcePush, remote, branch, cx, force_push)
    }

    /// Runs `push` on a fresh preflight, unless the repository was left while it ran.
    fn run_push_like(
        &mut self,
        action: OpAction,
        remote: String,
        branch: String,
        cx: &mut Context<Self>,
        push: impl AsyncFnOnce(
            &Flow,
            String,
            String,
            gitpreflight::PushPreflight,
            &mut AsyncApp,
        ) -> Result<(), CallError>
        + 'static,
    ) -> Done<()> {
        self.run_transfer(action, cx, async move |flow, cx| {
            let preflight = flow
                .push_preflight(branch.clone(), remote.clone(), cx)
                .await?;
            if !flow.current(cx) {
                return Ok(());
            }
            push(flow, remote, branch, preflight, cx).await
        })
    }

    /// Runs a remote operation unless another write holds the repository.
    fn run_transfer(
        &mut self,
        action: OpAction,
        cx: &mut Context<Self>,
        run: impl AsyncFnOnce(&Flow, &mut AsyncApp) -> Result<(), CallError> + 'static,
    ) -> Done<()> {
        let flow = self.flow(cx).filter(|_| !self.busy);
        let task = cx.spawn(async move |_, cx| {
            let Some(flow) = flow else {
                return;
            };
            if let Err(error) = run(&flow, cx).await {
                flow.rejected(cx, action, &error, false);
            }
        });
        finish(task, cx)
    }

    /// Whether a running remote operation was told to stop.
    pub fn cancel_remote(&mut self, cx: &mut Context<Self>) -> Task<Result<bool, CallError>> {
        let Some(repo_id) = self.repo_id.clone() else {
            return Task::ready(Ok(false));
        };
        let call = request!(
            self.window,
            GIT_SERVICE_REMOTE_CANCEL,
            GitRemoteCancelArgs,
            gitrpc::RemoteCancelParams { repo_id },
            cx
        );
        cx.spawn(async move |_, _| call.await.map(|r| r.cancelled))
    }
}

/// True when the working tree landed on a branch the user chose.
async fn checkout(
    flow: &Flow,
    target: &str,
    mode: CheckoutMode,
    cx: &mut AsyncApp,
) -> Result<bool, CallError> {
    let params = gitrpc::PreflightCheckoutParams {
        repo_id: flow.repo_id.clone(),
        target: target.to_owned(),
        mode: mode.wire().to_owned(),
    };
    let preflight: CheckoutPreflight = request!(
        flow.window()?,
        GIT_SERVICE_PREFLIGHT_CHECKOUT,
        GitPreflightCheckoutArgs,
        params,
        cx
    )
    .await?;
    let checkout_op = |mode: CheckoutMode, discard_local_changes, auto_stash| OpRequest {
        kind: "checkout".into(),
        target: target.to_owned(),
        mode: mode.wire().to_owned(),
        discard_local_changes,
        auto_stash,
        ..OpRequest::default()
    };

    let setting = flow
        .update(cx, |ops, cx| {
            ops.settings.read(cx).get().kira_space_checkout_auto_stash
        })
        .unwrap_or(false);
    if let Some((auto_mode, auto_stash)) = auto_route(&preflight, mode, setting) {
        let from = flow
            .update(cx, |ops, cx| {
                ops.refs.read(cx).current_branch_name().map(str::to_owned)
            })
            .flatten();
        let worktree = preflight
            .blockers
            .iter()
            .find(|b| b.kind == "worktreeConflict")
            .map(|b| b.worktree_path.clone());
        let after = After::from(
            flow.op(checkout_op(auto_mode, false, auto_stash), cx)
                .await?,
        );
        flow.apply(cx, &after);
        if !after.ok {
            flow.fail(cx, OpAction::Checkout, after.error, true, false);
            return Ok(false);
        }
        flow.say(cx, |cx| {
            let mut parts = Vec::new();
            if let Some(from) = from.as_deref().filter(|_| auto_stash) {
                let count = i64::try_from(blocked_path_count(&preflight)).unwrap_or(i64::MAX);
                parts.push(t(
                    cx,
                    git::OP_AUTO_STASH_BODY,
                    &[("count", Arg::Count(count)), ("branch", from.into())],
                ));
            }
            if auto_mode == CheckoutMode::Detach
                && mode != CheckoutMode::Detach
                && let Some(path) = worktree.as_deref()
            {
                parts.push(t(
                    cx,
                    git::OP_AUTO_DETACH_BODY,
                    &[
                        ("target", short_target(target).into()),
                        ("path", path.into()),
                    ],
                ));
            }
            if parts.is_empty() {
                checkout_announcement(cx, &preflight, target)
            } else {
                let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
                join_sentences(&parts)
            }
        });
        // The blocked checkout was resolved for the user: no pull is offered on top.
        return Ok(false);
    }

    let mut discard = false;
    if preflight.verdict == "blocked" {
        let shown = preflight.clone();
        let Some(answer) = flow.update(cx, |ops, cx| {
            cx.notify();
            ops.checkout.ask(shown)
        }) else {
            return Ok(false);
        };
        let route = answer.recv().await.ok();
        if !flow.current(cx) {
            return Ok(false);
        }
        match route {
            None => {
                flow.say(cx, |cx| say(cx, git::OP_CANCELLED_CHECKOUT_ANNOUNCE));
                return Ok(false);
            }
            Some(CheckoutRoute::StashAndCarry) => {
                let target = target.to_owned();
                flow.stash_and_carry(
                    Middle::Op(checkout_op(mode, false, false)),
                    OpAction::Checkout,
                    move |cx| {
                        let place = if mode == CheckoutMode::Detach {
                            t(
                                cx,
                                git::OP_DETACHED_TARGET_LABEL,
                                &[("target", target.as_str().into())],
                            )
                        } else {
                            target.clone()
                        };
                        t(
                            cx,
                            git::OP_CHECKOUT_ANNOUNCE,
                            &[("where", Arg::Text(place))],
                        )
                    },
                    cx,
                )
                .await?;
                return Ok(false);
            }
            Some(CheckoutRoute::Discard) => discard = true,
        }
    }
    let after = After::from(flow.op(checkout_op(mode, discard, false), cx).await?);
    flow.apply(cx, &after);
    if after.ok {
        flow.say(cx, |cx| checkout_announcement(cx, &preflight, target));
    } else {
        flow.fail(cx, OpAction::Checkout, after.error, true, false);
    }
    Ok(after.ok && mode == CheckoutMode::Switch)
}

/// Asks to pull a branch that was behind when it was switched to.
async fn offer_pull(
    flow: &Flow,
    target: String,
    track: Option<serde_json::Value>,
    cx: &mut AsyncApp,
) {
    let behind = track
        .as_ref()
        .and_then(|t| t.get("behind"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);
    if behind <= 0 {
        return;
    }
    let asked = flow.update(cx, |ops, cx| {
        let upstream = ops.refs.read(cx).branch(&target)?.upstream.clone()?;
        let remote = remote_from_upstream_ref(&upstream)?.to_owned();
        cx.notify();
        let prompt = PostCheckoutPull {
            branch: target.clone(),
            remote: remote.clone(),
            upstream_short_name: upstream
                .strip_prefix("refs/remotes/")
                .unwrap_or(&upstream)
                .to_owned(),
            behind,
        };
        Some((remote, ops.post_checkout_pull.ask(prompt)))
    });
    let Some(Some((remote, answer))) = asked else {
        return;
    };
    if answer.recv().await.is_err() {
        return;
    }
    if let Some(pulled) = flow.update(cx, |ops, cx| ops.run_pull(remote, target, None, cx)) {
        pulled.recv().await.ok();
    }
}

async fn pull(
    flow: &Flow,
    remote: String,
    branch: String,
    explicit: Option<gitpreflight::PullStrategy>,
    cx: &mut AsyncApp,
) -> Result<(), CallError> {
    let preflight = flow.pull_preflight(branch.clone(), cx).await?;
    if !flow.current(cx) {
        return Ok(());
    }
    let source = match &explicit {
        Some(_) => gitpreflight::PullStrategySource("explicit".into()),
        None => preflight.source.clone(),
    };
    let rebase_merges = explicit.is_none() && preflight.rebase_merges;
    let strategy = explicit.unwrap_or_else(|| preflight.strategy.clone());
    flow.update(cx, |ops, cx| {
        ops.pull_strategy = Some((strategy.clone(), source));
        cx.notify();
    });
    let params = RemoteRunParams {
        branch: branch.clone(),
        strategy: strategy.0.to_string(),
        rebase_merges,
        ..remote_params(&flow.repo_id, "pull", &remote)
    };
    let done = {
        let (remote, branch, strategy) = (remote.clone(), branch.clone(), strategy.0.to_string());
        move |cx: &App| {
            t(
                cx,
                git::OP_PULLED_ANNOUNCE,
                &[
                    ("remote", remote.as_str().into()),
                    ("branch", branch.as_str().into()),
                    ("strategy", strategy.as_str().into()),
                ],
            )
        }
    };
    if preflight.blockers.is_empty() {
        flow.run_remote("pull", params, Box::new(done), OpAction::Pull, cx)
            .await;
        return Ok(());
    }
    let Some(answer) = flow.update(cx, |ops, cx| {
        cx.notify();
        ops.pull.ask(preflight)
    }) else {
        return Ok(());
    };
    let proceed = answer.recv().await.is_ok();
    if !flow.current(cx) {
        return Ok(());
    }
    if !proceed {
        flow.say(cx, |cx| say(cx, git::OP_CANCELLED_PULL_ANNOUNCE));
        return Ok(());
    }
    // Another operation may have started while the question was open.
    if !flow.take_busy(cx) {
        return Ok(());
    }
    let carried = flow
        .stash_and_carry(Middle::Remote(params), OpAction::Pull, done, cx)
        .await;
    flow.release(cx);
    carried
}

async fn push(
    flow: &Flow,
    remote: String,
    branch: String,
    preflight: gitpreflight::PushPreflight,
    cx: &mut AsyncApp,
) -> Result<(), CallError> {
    let params = RemoteRunParams {
        branch: branch.clone(),
        set_upstream: preflight.would_set_upstream,
        ..remote_params(&flow.repo_id, "push", &remote)
    };
    let announce: Announce = Box::new(move |cx| {
        t(
            cx,
            git::OP_PUSHED_ANNOUNCE,
            &[
                ("branch", branch.as_str().into()),
                ("remote", remote.as_str().into()),
            ],
        )
    });
    flow.run_remote("push", params, announce, OpAction::Push, cx)
        .await;
    Ok(())
}

async fn force_push(
    flow: &Flow,
    remote: String,
    branch: String,
    preflight: gitpreflight::PushPreflight,
    cx: &mut AsyncApp,
) -> Result<(), CallError> {
    let expected_remote_tip = preflight.remote_tip.clone();
    let question = PendingForcePush {
        remote: remote.clone(),
        branch: branch.clone(),
        preflight,
    };
    let Some(answer) = flow.update(cx, |ops, cx| {
        cx.notify();
        ops.force_push.ask(question)
    }) else {
        return Ok(());
    };
    let route = answer.recv().await.ok();
    if !flow.current(cx) {
        return Ok(());
    }
    let Some(route) = route else {
        flow.say(cx, |cx| say(cx, git::OP_CANCELLED_FORCE_PUSH_ANNOUNCE));
        return Ok(());
    };
    let params = RemoteRunParams {
        branch: branch.clone(),
        expected_remote_tip,
        plain_force: route.plain,
        confirm_token: route.confirm_token.unwrap_or_default(),
        ..remote_params(&flow.repo_id, "forcePush", &remote)
    };
    let announce: Announce = Box::new(move |cx| {
        t(
            cx,
            git::OP_FORCE_PUSHED_ANNOUNCE,
            &[
                ("branch", branch.as_str().into()),
                ("remote", remote.as_str().into()),
            ],
        )
    });
    flow.run_remote("forcePush", params, announce, OpAction::ForcePush, cx)
        .await;
    Ok(())
}

async fn stash_push(
    flow: &Flow,
    push: StashPush,
    cx: &mut AsyncApp,
) -> Result<OpResult, CallError> {
    let before = flow.stashes(cx).await?.len();
    let result = flow.op(stash_push_op(push), cx).await?;
    let after = After::from(result.clone());
    flow.apply(cx, &after);
    if !after.ok {
        flow.fail(cx, OpAction::Stash, after.error, true, false);
        return Ok(result);
    }
    let pushed = flow.stashes(cx).await?.len() > before;
    flow.say(cx, move |cx| {
        say(
            cx,
            if pushed {
                git::OP_STASHED_ANNOUNCE
            } else {
                git::OP_NOTHING_TO_STASH_ANNOUNCE
            },
        )
    });
    Ok(result)
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod tests;
