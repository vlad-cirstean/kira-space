//! Who last changed the caret's line: resolved after a short rest, kept per line.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Subscription, Task};
use kira_core::clock::Clock;
use kira_core::text::t;
use kira_core::timer::Debounce;
use kira_core::work::blame::{self, BlameLine, UNCOMMITTED_SHA, clamp_subject};
use kira_git_state::client::{GitWindow, RepoHold};
use kira_git_state::on_repo_changed;
use kira_i18n::messages::catalog::{common, space};
use kira_i18n::{Translator, format};
use kira_query::client::{self, CallError};
use kira_wire::bridge::{self, AdeTaskFileBlameArgs, GitBlameLineArgs};
use kira_wire::gitrpc::BlameLineParams;
use kira_wire::porcelain;

const REST: Duration = Duration::from_millis(150);
const KEPT: usize = 2000;

/// `None`: the line has no blame, such as a file git does not track.
pub type Blaming = Task<Option<porcelain::BlameLine>>;

pub trait BlameSource: 'static {
    fn line(&self, line: u32, cx: &mut App) -> Blaming;

    /// The repository whose changes move the answers.
    fn repo_id(&self) -> &str;
}

/// Blame through the repository `hold` keeps open, of the worktree or of `rev`.
pub struct GitBlame {
    pub git: Entity<GitWindow>,
    pub hold: Rc<RepoHold>,
    pub repo_id: String,
    /// Empty: the worktree.
    pub rev: String,
    pub path: String,
}

impl BlameSource for GitBlame {
    fn line(&self, line: u32, cx: &mut App) -> Blaming {
        let (git, opened) = (self.git.clone(), self.hold.opened());
        let params = BlameLineParams {
            repo_id: self.repo_id.clone(),
            path: self.path.clone(),
            line: i64::from(line),
            rev: self.rev.clone(),
        };
        cx.spawn(async move |cx| {
            opened.await?.ok()?;
            let call = cx.update(|cx| {
                git.update(cx, |git, cx| {
                    git.call(
                        bridge::GIT_SERVICE_BLAME_LINE,
                        move |window_key| GitBlameLineArgs { window_key, params },
                        cx,
                    )
                })
            });
            let answer: Result<porcelain::BlameLine, CallError> = call.await;
            answer.ok()
        })
    }

    fn repo_id(&self) -> &str {
        &self.repo_id
    }
}

/// Blame of a file in a task branch's worktree, through the task service.
pub struct TaskBlame {
    pub branch_id: String,
    pub path: String,
}

impl BlameSource for TaskBlame {
    fn line(&self, line: u32, cx: &mut App) -> Blaming {
        let args = AdeTaskFileBlameArgs {
            branch_id: self.branch_id.clone(),
            path: self.path.clone(),
            line: i64::from(line),
        };
        let call = client::call(bridge::ADE_TASK_SERVICE_TASK_FILE_BLAME, (args,), cx);
        cx.background_spawn(async move { call.wait().await.ok() })
    }

    /// No repository events reach a task worktree; a save reads the lines anew.
    fn repo_id(&self) -> &str {
        ""
    }
}

/// `<author>, <age>`, for a status bar.
pub(crate) fn byline(translator: &Translator, shown: &BlameLine, cx: &App) -> Option<String> {
    let BlameLine::Resolved {
        author,
        author_time_seconds,
        ..
    } = shown
    else {
        return annotation(translator, shown, cx);
    };
    Some(blame::byline(translator, author, *author_time_seconds, cx))
}

/// What a hover over the annotation says: the subject, then the author and date.
pub(crate) fn hint(shown: &BlameLine, cx: &App) -> Option<String> {
    match shown {
        BlameLine::None => None,
        BlameLine::Uncommitted { .. } => Some(t(cx, space::REPO_BLAME_UNCOMMITTED_TOOLTIP, &[])),
        BlameLine::Resolved {
            author,
            author_time_seconds,
            summary,
            ..
        } => {
            let mut subject = clamp_subject(summary);
            if subject.is_empty() {
                subject = t(cx, space::REPO_BLAME_NO_MESSAGE_LABEL, &[]);
            }
            let date = format::absolute_utc(*author_time_seconds);
            let pair = [
                ("first", author.as_str().into()),
                ("second", date.as_str().into()),
            ];
            let by = t(cx, common::COMMA_PAIR_LABEL, &pair);
            Some(format!("{subject}\n{by}"))
        }
    }
}

/// `<author>, <age> · <subject>`.
pub(crate) fn annotation(translator: &Translator, shown: &BlameLine, cx: &App) -> Option<String> {
    match shown {
        BlameLine::None => None,
        BlameLine::Uncommitted { .. } => Some(t(cx, common::CHANGES_UNCOMMITTED_LABEL, &[])),
        BlameLine::Resolved {
            author,
            author_time_seconds,
            summary,
            ..
        } => {
            let subject = clamp_subject(summary);
            if subject.is_empty() {
                return byline(translator, shown, cx);
            }
            let now = Clock::now(cx).as_millisecond();
            let age = format::age_compact(translator, *author_time_seconds, now);
            Some(t(
                cx,
                space::REPO_BLAME_LINE_LABEL,
                &[
                    ("author", author.as_str().into()),
                    ("when", age.into()),
                    ("subject", subject.into()),
                ],
            ))
        }
    }
}

/// The blame of one editor's caret line.
pub struct LineBlame {
    source: Rc<dyn BlameSource>,
    cache: HashMap<u32, Option<porcelain::BlameLine>>,
    line: u32,
    shown: BlameLine,
    rest: Debounce<LineBlame>,
    asked: Option<Task<()>>,
    _changed: Subscription,
}

impl LineBlame {
    pub fn new(source: Rc<dyn BlameSource>, line: u32, cx: &mut Context<Self>) -> Self {
        let changed = on_repo_changed(
            cx,
            |this: &Self| Some(this.source.repo_id()),
            |this, kind, cx| {
                if kind != "changeRequestsChanged" {
                    this.invalidate(cx);
                }
            },
        );
        let mut blame = Self {
            source,
            cache: HashMap::new(),
            line: 0,
            shown: BlameLine::None,
            rest: Debounce::new(REST),
            asked: None,
            _changed: changed,
        };
        blame.at(line, cx);
        blame
    }

    pub fn shown(&self) -> &BlameLine {
        &self.shown
    }

    /// The caret is on `line`, counted from 1.
    pub fn at(&mut self, line: u32, cx: &mut Context<Self>) {
        if line == self.line {
            return;
        }
        self.line = line;
        self.asked = None;
        self.rest.cancel();
        if let Some(known) = self.cache.get(&line) {
            let known = known.clone();
            self.show(known, cx);
            return;
        }
        self.show(None, cx);
        self.rest.call(cx, move |this, cx| this.ask(line, cx));
    }

    fn ask(&mut self, line: u32, cx: &mut Context<Self>) {
        let asked = self.source.line(line, cx);
        self.asked = Some(cx.spawn(async move |this, cx| {
            let answer = asked.await;
            this.update(cx, |this, cx| {
                if this.cache.len() >= KEPT {
                    this.cache.clear();
                }
                this.cache.insert(line, answer.clone());
                this.show(answer, cx);
            })
            .ok();
        }));
    }

    fn invalidate(&mut self, cx: &mut Context<Self>) {
        self.cache.clear();
        let line = std::mem::take(&mut self.line);
        self.at(line, cx);
    }

    fn show(&mut self, answer: Option<porcelain::BlameLine>, cx: &mut Context<Self>) {
        let line = self.line;
        self.shown = match answer {
            None => BlameLine::None,
            Some(found) if found.sha == UNCOMMITTED_SHA => BlameLine::Uncommitted { line },
            Some(found) => BlameLine::Resolved {
                line,
                sha: found.sha,
                author: found.author,
                author_time_seconds: found.author_time_seconds,
                summary: found.summary,
            },
        };
        cx.notify();
    }
}
