//! The head of every listed code repository, read again when an open one's refs move.

use kira_core::text::short_sha;
use std::collections::HashMap;

use gpui::{App, Context, Entity, Subscription, Task};
use kira_core::log;
use kira_core::text::t;
use kira_i18n::messages::catalog::space;
use kira_query::{client, hub};
use kira_wire::bridge::{self, CodeRepoHeadsArgs};
use kira_wire::channels;
use kira_wire::gitclient::HeadState;

use crate::client::{GitWindow, RepoHold};

struct Open {
    _hold: RepoHold,
    git_repo_id: Option<String>,
    _opening: Task<()>,
}

pub struct RepoHeads {
    window: Entity<GitWindow>,
    heads: HashMap<String, HeadState>,
    /// By code repository id: the open workspaces.
    open: HashMap<String, Open>,
    listed: Vec<String>,
    warned: bool,
    _changed: Subscription,
}

impl RepoHeads {
    pub fn new(window_key: &str, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let changed = hub::subscribe(channels::GIT_REPO_CHANGED, cx, move |push, cx| {
            weak.update(cx, |this: &mut Self, cx| {
                let moved: Vec<String> = match &push.payload {
                    Ok(event) if event.kind != "refsChanged" => return,
                    Ok(event) => this
                        .open
                        .iter()
                        .filter(|(_, o)| o.git_repo_id.as_deref() == Some(&event.repo_id))
                        .map(|(id, _)| id.clone())
                        .collect(),
                    // A refused event may have been any open repository's.
                    Err(_) => this.open.keys().cloned().collect(),
                };
                if !moved.is_empty() {
                    this.refresh(moved, cx);
                }
            })
            .ok();
        });
        let weak = cx.weak_entity();
        let dropped = hub::on_resync(cx, move |cx| {
            weak.update(cx, |this: &mut Self, cx| {
                let mut ids = this.listed.clone();
                ids.extend(
                    this.open
                        .keys()
                        .filter(|id| !this.listed.contains(id))
                        .cloned(),
                );
                if !ids.is_empty() {
                    this.refresh(ids, cx);
                }
            })
            .ok();
        });
        Self {
            window: GitWindow::of(window_key, cx),
            heads: HashMap::new(),
            open: HashMap::new(),
            listed: Vec::new(),
            warned: false,
            _changed: Subscription::join(changed, dropped),
        }
    }

    /// The row label: the branch, a detached commit, or empty while unknown.
    pub fn label(&self, code_repo_id: &str, cx: &App) -> String {
        let Some(head) = self.heads.get(code_repo_id) else {
            return String::new();
        };
        match head.kind.as_str() {
            "detached" => {
                let sha = short_sha(&head.sha);
                t(cx, space::REPO_HEADS_DETACHED_LABEL, &[("sha", sha.into())])
            }
            // A branch, or the one an unborn HEAD points at.
            _ => head.name.clone(),
        }
    }

    /// The repositories on show; `known` also keeps the hidden ones' last heads.
    pub fn set_repos(&mut self, known: &[String], listed: Vec<String>, cx: &mut Context<Self>) {
        self.heads.retain(|id, _| known.contains(id));
        self.listed = listed;
        self.refresh(self.listed.clone(), cx);
    }

    /// Holds every open workspace's repository, so its refs are watched.
    pub fn set_open(&mut self, open: &[(String, String)], cx: &mut Context<Self>) {
        self.open.retain(|id, _| open.iter().any(|(o, _)| o == id));
        for (id, path) in open {
            if self.open.contains_key(id) {
                continue;
            }
            let hold = self.window.update(cx, |w, cx| w.hold(path, cx));
            let opened = hold.opened();
            let key = id.clone();
            let opening = cx.spawn(async move |this, cx| {
                let Some(Ok(opened)) = opened.await else {
                    return;
                };
                let git_repo_id = crate::client::repo_id(&opened).map(str::to_owned);
                this.update(cx, |this, _| {
                    if let Some(open) = this.open.get_mut(&key) {
                        open.git_repo_id = git_repo_id;
                    }
                })
                .ok();
            });
            self.open.insert(
                id.clone(),
                Open {
                    _hold: hold,
                    git_repo_id: None,
                    _opening: opening,
                },
            );
        }
    }

    pub fn refresh(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let call = client::call(
            bridge::CODE_WORKSPACE_SERVICE_REPO_HEADS,
            (CodeRepoHeadsArgs { ids },),
            cx,
        );
        cx.spawn(async move |this, cx| {
            let read = call.await;
            this.update(cx, |this, cx| match read {
                Ok(rows) => {
                    for row in rows {
                        match row.head {
                            Some(head) => this.heads.insert(row.id, head),
                            None => this.heads.remove(&row.id),
                        };
                    }
                    cx.notify();
                }
                Err(error) => {
                    if !this.warned {
                        log::warn("repoHeads", "refresh failed", Some(&error));
                    }
                    this.warned = true;
                }
            })
            .ok();
        })
        .detach();
    }
}
