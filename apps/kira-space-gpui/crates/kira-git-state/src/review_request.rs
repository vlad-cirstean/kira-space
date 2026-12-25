//! One branch's change request as its host sees it: the state read for review, and the posts.

use std::time::Duration;

use gpui::{App, Context, Entity, Subscription, Task};
use kira_core::clock::Clock;
use kira_core::timer::Debounce;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::space;
use kira_wire::{gitreview, gitrpc};

use crate::client::{GitWindow, RepoHold};
use crate::host::open_page;
use crate::scope::{RefsFollower, on_refs_changed, request};

/// Wait after a ref change before asking the host again.
const SETTLE: Duration = Duration::from_millis(300);
/// How old an answer is before a returning window asks the host again, in milliseconds.
const FRESH_MS: i64 = 60_000;

#[derive(Clone, Debug)]
pub struct Target {
    /// The repository's root, held so the backend knows `repo_id`.
    pub root: String,
    pub repo_id: String,
    pub branch: String,
    /// `0` to look the request up by `branch`.
    pub number: i64,
}

pub enum Post {
    /// `event` is `approve`, `comment` or `requestChanges`.
    Review {
        number: i64,
        event: &'static str,
        body: String,
        head_sha: String,
    },
    /// A comment in the conversation.
    Comment { number: i64, body: String },
    /// A comment on lines of one file at the request's head.
    Line {
        number: i64,
        path: String,
        range: gitreview::LineRange,
        head_sha: String,
        body: String,
    },
}

/// Why a merged or closed request takes no review or line comment.
pub fn closed_hint(state: &str) -> Option<Message> {
    match state {
        "merged" => Some(space::ADE_REVIEW_ACTIONS_MERGED_HINT),
        "closed" => Some(space::ADE_REVIEW_ACTIONS_CLOSED_HINT),
        _ => None,
    }
}

pub struct ReviewRequest {
    window: Entity<GitWindow>,
    target: Target,
    hold: RepoHold,
    state: Option<gitrpc::ChangeRequestReviewStateResult>,
    error: Option<String>,
    fetching: bool,
    /// When `state` was read, in Unix milliseconds.
    read_at: Option<i64>,
    settle: Debounce<Self>,
    loading: Option<Task<()>>,
    _refs: Subscription,
}

impl RefsFollower for ReviewRequest {
    fn followed_repo(&self) -> Option<&str> {
        Some(&self.target.repo_id)
    }

    fn refs_moved(&mut self, cx: &mut Context<Self>) {
        self.settle.call(cx, |this, cx| this.reload(cx));
    }
}

impl ReviewRequest {
    pub fn new(window: Entity<GitWindow>, target: Target, cx: &mut Context<Self>) -> Self {
        let hold = window.update(cx, |window, cx| window.hold(&target.root, cx));
        let mut requests = Self {
            window,
            target,
            hold,
            state: None,
            error: None,
            fetching: false,
            read_at: None,
            settle: Debounce::new(SETTLE),
            loading: None,
            _refs: on_refs_changed(cx),
        };
        requests.reload(cx);
        requests
    }

    /// The last answer, kept while the next one is read.
    pub fn state(&self) -> Option<&gitrpc::ChangeRequestReviewStateResult> {
        self.state.as_ref()
    }

    /// Why the last read failed.
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn fetching(&self) -> bool {
        self.fetching
    }

    /// Reads the host again unless the last answer is still fresh.
    pub fn reload_if_old(&mut self, cx: &mut Context<Self>) {
        let now = Clock::now(cx).as_millisecond();
        if self.read_at.is_none_or(|at| now - at >= FRESH_MS) {
            self.reload(cx);
        }
    }

    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let opened = self.hold.opened();
        let window = self.window.clone();
        let params = gitrpc::ChangeRequestReviewStateParams {
            repo_id: self.target.repo_id.clone(),
            branch: self.target.branch.clone(),
            number: self.target.number,
        };
        self.fetching = true;
        self.loading = Some(cx.spawn(async move |this, cx| {
            opened.await;
            let call = request!(
                window,
                GIT_SERVICE_CHANGE_REQUEST_REVIEW_STATE,
                GitChangeRequestReviewStateArgs,
                params,
                cx
            );
            let read = call.await;
            this.update(cx, |this, cx| {
                this.fetching = false;
                match read {
                    Ok(read) => {
                        this.error = None;
                        this.state = Some(read);
                        this.read_at = Some(Clock::now(cx).as_millisecond());
                    }
                    Err(error) => this.error = Some(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    /// Opens the request's page in the browser.
    pub fn open_page(&self, number: i64, cx: &mut App) {
        let page = open_page(&self.window, &self.target.repo_id, number, cx);
        cx.spawn(async move |_| {
            if let Err(error) = page.await {
                kira_core::log::warn("review", "opening the change request failed", Some(&error));
            }
        })
        .detach();
    }

    pub fn post(
        &self,
        post: Post,
        cx: &mut App,
    ) -> Task<Result<gitrpc::ChangeRequestPostResult, String>> {
        let repo_id = self.target.repo_id.clone();
        let window = self.window.clone();
        let call = match post {
            Post::Review {
                number,
                event,
                body,
                head_sha,
            } => {
                let params = gitrpc::ChangeRequestSubmitReviewParams {
                    repo_id,
                    number,
                    event: event.to_owned(),
                    body,
                    head_sha,
                };
                request!(
                    window,
                    GIT_SERVICE_CHANGE_REQUEST_SUBMIT_REVIEW,
                    GitChangeRequestSubmitReviewArgs,
                    params,
                    cx
                )
            }
            Post::Comment { number, body } => {
                let params = gitrpc::ChangeRequestCommentParams {
                    repo_id,
                    number,
                    body,
                };
                request!(
                    window,
                    GIT_SERVICE_CHANGE_REQUEST_COMMENT,
                    GitChangeRequestCommentArgs,
                    params,
                    cx
                )
            }
            Post::Line {
                number,
                path,
                range,
                head_sha,
                body,
            } => {
                let params = gitrpc::ChangeRequestLineCommentParams {
                    repo_id,
                    number,
                    path,
                    range,
                    head_sha,
                    body,
                };
                let call = request!(
                    window,
                    GIT_SERVICE_CHANGE_REQUEST_LINE_COMMENT,
                    GitChangeRequestLineCommentArgs,
                    params,
                    cx
                );
                cx.background_executor().spawn(async move {
                    let posted = call.await?;
                    Ok(gitrpc::ChangeRequestPostResult {
                        kind: posted.kind,
                        status: posted.status,
                    })
                })
            }
        };
        cx.background_executor()
            .spawn(async move { call.await.map_err(|error| error.to_string()) })
    }
}
