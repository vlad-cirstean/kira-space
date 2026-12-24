//! The board's own approval kinds.

use std::rc::Rc;

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Window, div,
};
use kira_core::approvals::{ApprovalKind, ApprovalsView};
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::space;
use kira_ui::controls::DATA_FONT;
use kira_ui::mark::{mark, text};
use kira_ui::tokens::colours;
use kira_wire::approvals::Item;
use serde_json::Value;

pub(crate) fn kinds() -> Vec<(&'static str, Rc<dyn ApprovalKind>)> {
    vec![("worktree.prepare", Rc::new(WorktreePrepare))]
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
        let task = item.payload["taskTitle"].as_str().unwrap_or_default();
        let parts: Vec<&str> = [task, item.origin.step.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        Some(parts.join(" · ").into())
    }

    fn content(
        &self,
        item: &Item,
        view: &Entity<ApprovalsView>,
        _: &mut Window,
        cx: &mut App,
    ) -> AnyView {
        let body = body(item, cx).unwrap_or_else(|| {
            let id = item.id.clone();
            view.update(cx, |view, cx| {
                view.mark_broken(&id);
                cx.notify();
            });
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
                .gap_2()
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
                .text_sm()
                .child(text(r.script.clone()));
            mark(
                "ade-worktree-prepare-repo",
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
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
                .gap_2()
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
