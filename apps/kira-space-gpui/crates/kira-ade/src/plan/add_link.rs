//! A link pasted into the branch search: the pull request or branch it names, or a new task from
//! an issue or Jira key.

use gpui::prelude::FluentBuilder as _;
use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, Styled as _, Subscription, div,
};
use kira_core::repos::CodeRepos;
use kira_core::stores::Shared;
use kira_core::text::t;
use kira_i18n::Arg;
use kira_i18n::messages::catalog::{common, space};
use kira_query::{client, client::Keep, key::Key, query::Query};
use kira_ui::controls::muted as quiet;
use kira_ui::controls::{
    BadgeVariant, ButtonVariant, ChipVariant, Hue, action_button, badge, branch_chip, clipped,
    colour_chip,
};
use kira_ui::controls::{Tone, toned};
use kira_ui::forms::field_error;
use kira_ui::scale::Space;
use kira_ui::style::KiraStyle as _;
use kira_ui::timer::Debounce;
use kira_ui::{column, row};
use kira_ui::{icon, mark};
use kira_wire::adewire::{HostLinkArgs, HostLinkTarget, LinkReading, LinkTextArgs};
use kira_wire::bridge;

use super::PlanView;
use super::add::watched;
use super::model::repo_label;
use crate::links::status_face;

/// What the branch search holds, as the backend reads it once typing pauses.
pub(super) struct LinkSearch {
    typed: String,
    settled: String,
    settle: Debounce<PlanView>,
    reading: Option<(Query<LinkReading>, Subscription)>,
    target: Option<(Query<HostLinkTarget>, Subscription)>,
}

/// What the typed link turned out to be.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Found {
    Plain,
    /// A pull request or a branch link: the target shows in place of the list.
    Target,
    /// An issue or a Jira key: a new task can be made from it.
    Intake,
}

impl LinkSearch {
    pub(super) fn new(settle: std::time::Duration) -> Self {
        Self {
            typed: String::new(),
            settled: String::new(),
            settle: Debounce::new(settle),
            reading: None,
            target: None,
        }
    }

    fn found(&self, attaching: bool, cx: &Context<PlanView>) -> Found {
        if self.typed != self.settled {
            return Found::Plain;
        }
        let kind = self
            .reading
            .as_ref()
            .and_then(|r| r.0.state(cx).data)
            .map(|r| r.kind.clone());
        match kind.as_deref() {
            Some("changeRequest" | "branch") => Found::Target,
            // Attaching cannot make a task: the host's refusal names the way forward.
            Some("issue" | "jira") if attaching => Found::Target,
            Some("issue" | "jira") => Found::Intake,
            _ => Found::Plain,
        }
    }
}

impl PlanView {
    pub(super) fn search_link(&mut self, typed: &str, cx: &mut Context<Self>) {
        let Some(add) = &mut self.add else {
            return;
        };
        let typed = typed.trim().to_string();
        if add.search.typed == typed {
            return;
        }
        add.search.typed = typed;
        add.search.target = None;
        self.adding.reset();
        cx.notify();
        let Some(add) = &mut self.add else {
            return;
        };
        add.search.settle.call(cx, |this, cx| {
            let Some(add) = &mut this.add else {
                return;
            };
            add.search.settled = add.search.typed.clone();
            add.search.reading = None;
            cx.notify();
            if add.search.settled.is_empty() {
                return;
            }
            let args = LinkTextArgs {
                text: add.search.settled.clone(),
            };
            add.search.reading = watched!(bridge::ADE_TASK_SERVICE_READ_LINK_TEXT, &(args,), cx);
        });
    }

    /// Asks the host once the settled text reads as a target.
    fn resolve_link(&mut self, cx: &mut Context<Self>) {
        let Some(add) = &mut self.add else {
            return;
        };
        if add.search.target.is_some()
            || add.search.found(add.attach.is_some(), cx) != Found::Target
        {
            return;
        }
        let args = HostLinkArgs {
            url: add.search.settled.clone(),
            task_id: String::new(),
        };
        let target = watched!(bridge::ADE_TASK_SERVICE_RESOLVE_HOST_LINK, &(args,), cx);
        if let Some(add) = &mut self.add {
            add.search.target = target;
        }
    }

    fn add_linked(&mut self, cx: &mut Context<Self>) {
        let Some(add) = &self.add else {
            return;
        };
        let args = HostLinkArgs {
            url: add.search.settled.clone(),
            task_id: add
                .attach
                .as_ref()
                .map_or_else(String::new, |a| a.0.clone()),
        };
        self.adding.run(
            cx,
            |this: &mut Self| &mut this.adding,
            move |cx| {
                let call = client::call(bridge::ADE_TASK_SERVICE_ADD_HOST_LINK, (args,), cx);
                async move { call.await }
            },
            |added, this, cx| this.made(added.task.id, cx),
        );
    }

    /// The block above the branch list, and whether it stands in place of the list.
    pub(super) fn link_block(&mut self, cx: &mut Context<Self>) -> (Option<AnyElement>, bool) {
        self.resolve_link(cx);
        let Some(add) = &self.add else {
            return (None, false);
        };
        match add.search.found(add.attach.is_some(), cx) {
            Found::Plain => (None, false),
            Found::Target => (Some(self.target_block(cx)), true),
            Found::Intake => (self.intake_block(cx), true),
        }
    }

    /// The link a new task would be made from, while the intake entry shows.
    pub(super) fn intake_link(&self, cx: &Context<Self>) -> Option<String> {
        let add = self.add.as_ref()?;
        (add.search.found(add.attach.is_some(), cx) == Found::Intake)
            .then(|| add.search.settled.clone())
    }

    fn intake_block(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let add = self.add.as_ref()?;
        let label = add.search.reading.as_ref()?.0.state(cx).data?.label.clone();
        let link = add.search.settled.clone();
        let view = cx.entity();
        let words = t(
            cx,
            space::ADE_ADD_BRANCH_INTAKE_LABEL,
            &[("label", Arg::Text(label))],
        );
        let button = action_button("ade-branch-intake")
            .label(words)
            .variant(ButtonVariant::Toolbar)
            .pending(self.adding.pending())
            .on_press(move |_, cx| {
                view.update(cx, |this, cx| {
                    this.create_task(String::new(), link.clone(), cx);
                });
            });
        Some(div().pad(Space::S2).child(button).into_any_element())
    }

    fn target_block(&self, cx: &mut Context<Self>) -> AnyElement {
        let block = column(Space::S2).pad(Space::S4);
        let Some(state) = self
            .add
            .as_ref()
            .and_then(|a| a.search.target.as_ref())
            .map(|t| t.0.state(cx))
        else {
            return block.into_any_element();
        };
        if state.loading {
            let words = t(cx, space::ADE_ADD_LINK_PENDING_LABEL, &[]);
            let line = kira_ui::controls::muted(words);
            return block
                .child(mark("ade-link-pending", line))
                .into_any_element();
        }
        if let Some(error) = state.error.map(kira_query::error::error_text) {
            return block
                .child(field_error("ade-link-error", error))
                .into_any_element();
        }
        let Some(target) = state.data else {
            return block.into_any_element();
        };
        let repos = self.repos(cx);
        let repo = repo_label(&repos, &target.code_repo_id);
        let hue = Shared::<CodeRepos>::try_get(cx)
            .and_then(|r| Hue::from_name(r.read(cx).color_of(&target.code_repo_id)));
        let request = target.change_request.as_ref();
        // A pull request reads as its title and state over its number; a branch as its name.
        let pill = match request {
            Some(request) => {
                let (state, tone) = status_face(&request.state.to_lowercase(), cx);
                column(Space::S0)
                    .child(
                        row(Space::S3)
                            .child(clipped(request.title.clone()).flex_1())
                            .child(toned(tone, state).flex_none()),
                    )
                    .child(
                        row(Space::S0)
                            .justify_end()
                            .child(quiet(format!("#{}", request.number))),
                    )
            }
            None => column(Space::S0).child(clipped(target.branch.clone()).font_data()),
        };
        let attaching = self.add.as_ref().is_some_and(|a| a.attach.is_some());
        let taken = !target.on_task_id.is_empty();
        let view = cx.entity();
        let button = action_button("ade-link-add")
            .label(t(
                cx,
                if attaching {
                    common::ACTION_ATTACH_LABEL
                } else {
                    common::ACTION_ADD_LABEL
                },
                &[],
            ))
            .variant(ButtonVariant::Dialog)
            .disabled(taken)
            .pending(self.adding.pending())
            .on_press(move |_, cx| view.update(cx, |this, cx| this.add_linked(cx)));
        let head = row(Space::S2)
            .child(icon(if request.is_some() {
                "git-pull-request"
            } else {
                "git-branch"
            }))
            .child(colour_chip(hue, repo))
            .child(mark("ade-link-target-pill", pill.min_w_0().flex_1()))
            .when(request.is_some(), |facts| {
                facts.child(branch_chip(target.branch.clone(), ChipVariant::Default))
            })
            .when(target.fork, |facts| {
                let words = t(
                    cx,
                    space::ADE_ADD_LINK_FORK_LABEL,
                    &[("owner", Arg::Text(target.head_owner.clone()))],
                );
                facts.child(
                    badge("ade-link-fork")
                        .variant(BadgeVariant::Info)
                        .label(words),
                )
            })
            .when(!target.author.is_empty(), |facts| {
                let words = t(
                    cx,
                    space::ADE_ADD_LINK_AUTHOR_LABEL,
                    &[("author", Arg::Text(target.author.clone()))],
                );
                facts.child(quiet(words))
            })
            .child(button);
        let on_task = taken.then(|| {
            let words = t(cx, space::ADE_ADD_LINK_ON_TASK_LABEL, &[]);
            let line = toned(Tone::Warn, words);
            mark("ade-link-on-task", line)
        });
        block
            .child(mark("ade-link-target", head))
            .children(on_task)
            .into_any_element()
    }
}
