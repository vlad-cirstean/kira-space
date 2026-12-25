//! The board's own approval kinds.

use kira_ui::scale::Space;
use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use kira_core::approvals::{ApprovalKind, ApprovalsView};
use kira_core::text::t;
use kira_core::view::approval::detail_row;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_markdown::{Fit, Flavour, Markdown};
use kira_ui::controls::DATA_FONT;
use kira_ui::mark::{mark, text};
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_wire::approvals::Item;
use serde_json::Value;

pub(crate) fn kinds() -> Vec<(&'static str, Rc<dyn ApprovalKind>)> {
    vec![
        ("task.create", Rc::new(TaskCreate)),
        ("worktree.prepare", Rc::new(WorktreePrepare)),
    ]
}

/// An orchestrator's request for one child task: approve or deny only.
struct TaskCreate;

/// The requester line: who asks, and the step it is on.
fn requester(item: &Item, key: &str) -> SharedString {
    let who = item.payload[key].as_str().unwrap_or_default();
    let parts: Vec<&str> = [who, item.origin.step.as_str()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect();
    parts.join(" · ").into()
}

struct Brief {
    body: Entity<Markdown>,
}

impl Render for Brief {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        mark(
            "ade-task-create-body",
            div().child(mark(
                "ade-task-create-brief",
                div().child(self.body.clone()),
            )),
        )
    }
}

struct ChildRepo {
    id: String,
    name: SharedString,
    base: SharedString,
}

struct ChildDetails {
    workflow: Option<SharedString>,
    repos: Vec<ChildRepo>,
}

fn child_repos(item: &Item, cx: &App) -> Option<Vec<ChildRepo>> {
    item.payload["repos"]
        .as_array()?
        .iter()
        .map(|r| {
            let base = r["base"].as_str()?;
            let base = if base.is_empty() {
                t(cx, space::ADE_REQUEST_TASK_CREATE_BASE_MAIN_LABEL, &[])
            } else {
                t(
                    cx,
                    space::ADE_REQUEST_TASK_CREATE_BASE_LABEL,
                    &[("base", Arg::Text(base.to_owned()))],
                )
            };
            Some(ChildRepo {
                id: r["codeRepoId"].as_str()?.to_owned(),
                name: field(r, "name")?,
                base: base.into(),
            })
        })
        .collect()
}

impl Render for ChildDetails {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let workflow = self.workflow.clone().map(|workflow| {
            mark(
                "ade-task-create-workflow",
                detail_row(
                    t(cx, space::COMMON_WORKFLOW_LABEL, &[]),
                    div().child(text(workflow)),
                ),
            )
        });
        let mut repos = div().flex().flex_col().gap_by(Space::S1);
        if self.repos.is_empty() {
            repos = repos.child(div().text_color(colours::FG_MUTED.hsla()).child(text(t(
                cx,
                space::ADE_REQUEST_TASK_CREATE_NO_REPOS_LABEL,
                &[],
            ))));
        }
        let repos = repos.children(self.repos.iter().map(|r| {
            let base = div()
                .min_w_0()
                .truncate()
                .text_color(colours::FG_MUTED.hsla())
                .child(text(r.base.clone()));
            mark(
                "ade-task-create-repo",
                div()
                    .flex()
                    .items_baseline()
                    .gap_by(Space::S4)
                    .min_w_0()
                    .child(div().font_family(DATA_FONT).child(text(r.name.clone())))
                    .child(mark("ade-task-create-base", base)),
            )
            .data("code-repo-id", r.id.clone())
        }));
        div().flex().flex_col().children(workflow).child(detail_row(
            t(cx, space::REPO_CONFIG_REPOSITORY_LABEL, &[]),
            mark("ade-task-create-repos", repos),
        ))
    }
}

impl ApprovalKind for TaskCreate {
    fn operation(&self, _: &Item, cx: &App) -> SharedString {
        t(cx, space::ADE_REQUEST_TASK_CREATE_OP_LABEL, &[]).into()
    }

    fn requester(&self, item: &Item, _: &App) -> Option<SharedString> {
        Some(requester(item, "parentTitle"))
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let brief = item.payload["brief"].as_str().unwrap_or_else(|| {
            broken(item, view, cx);
            ""
        });
        let body = cx.new(|_| {
            Markdown::new(
                "ade-task-create",
                item.payload["title"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                Flavour::Note,
                Fit::Content,
            )
        });
        body.update(cx, |body, cx| {
            body.set_text(kira_markdown::hard_breaks(brief), window, cx);
        });
        cx.new(|_| Brief { body }).into()
    }

    fn details(&self, item: &Item, _: &mut Window, cx: &mut App) -> Option<AnyView> {
        let repos = child_repos(item, cx)?;
        let workflow = field(&item.payload, "workflow").filter(|w| !w.is_empty());
        Some(cx.new(|_| ChildDetails { workflow, repos }).into())
    }
}

fn broken(item: &Item, view: &Entity<ApprovalsView>, cx: &mut App) {
    let id = item.id.clone();
    view.update(cx, |view, cx| {
        view.mark_broken(&id);
        cx.notify();
    });
}

/// The prepare script of someone else's branch that an agent wants to run: approve or deny only.
struct WorktreePrepare;

fn field(value: &Value, key: &str) -> Option<SharedString> {
    value[key].as_str().map(|s| s.to_owned().into())
}

struct Repo {
    repo: SharedString,
    branch: SharedString,
    script: SharedString,
}

struct Body {
    note: SharedString,
    repos: Vec<Repo>,
}

fn body(item: &Item, cx: &App) -> Option<Body> {
    let payload = &item.payload;
    let owner = Arg::Text(payload["owner"].as_str()?.to_owned());
    let repos = payload["repos"]
        .as_array()?
        .iter()
        .map(|r| {
            Some(Repo {
                repo: field(r, "repo")?,
                branch: field(r, "branch")?,
                script: field(r, "script")?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let note = t(
        cx,
        space::ADE_TASK_PANEL_REVIEW_NOTE_BODY,
        &[("owner", owner)],
    );
    Some(Body {
        note: note.into(),
        repos,
    })
}

impl ApprovalKind for WorktreePrepare {
    fn operation(&self, _: &Item, cx: &App) -> SharedString {
        t(cx, space::ADE_REQUEST_WORKTREE_PREPARE_OP_LABEL, &[]).into()
    }

    fn requester(&self, item: &Item, _: &App) -> Option<SharedString> {
        Some(requester(item, "taskTitle"))
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let body = body(item, cx).unwrap_or_else(|| {
            broken(item, view, cx);
            Body {
                note: SharedString::default(),
                repos: Vec::new(),
            }
        });
        cx.new(|_| body).into()
    }
}

impl Render for Body {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let repos = self.repos.iter().map(|r| {
            let head = div()
                .flex()
                .items_baseline()
                .gap_by(Space::S4)
                .min_w_0()
                .font_family(DATA_FONT)
                .child(div().child(text(r.repo.clone())))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(r.branch.clone())),
                );
            let script = div()
                .font_family(DATA_FONT)
                .text_scale(TextSize::Sm)
                .child(text(r.script.clone()));
            mark(
                "ade-worktree-prepare-repo",
                div()
                    .flex()
                    .flex_col()
                    .gap_by(Space::S1)
                    .min_w_0()
                    .child(head)
                    .child(mark("ade-worktree-prepare-script", script)),
            )
        });
        mark(
            "ade-worktree-prepare-body",
            div()
                .flex()
                .flex_col()
                .gap_by(Space::S4)
                .child(mark(
                    "ade-worktree-prepare-note",
                    div()
                        .text_color(colours::FG_MUTED.hsla())
                        .child(text(self.note.clone())),
                ))
                .children(repos),
        )
    }
}
