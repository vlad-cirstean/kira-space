//! The routed git ops of a host task's branches that did not finish: a blocked one carries git's
//! reason, a replayed one waited in the host's queue while the desktop was away.

use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _,
    Subscription, div,
};
use kira_core::text::t;
use kira_i18n::messages::catalog::{common, space};
use kira_query::client::Keep;
use kira_query::key::Key;
use kira_query::query::Query;
use kira_ui::controls::badge;
use kira_ui::scale::Space;
use kira_ui::style::{KiraStyle as _, TextSize};
use kira_ui::tokens::colours;
use kira_ui::{mark, text};
use kira_wire::bridge::{self, HostIdArgs, HostOpView};

use crate::plan::{PlanView, watched};

/// The ops read of the selected task's host, with the host it is for.
pub(crate) type HostOps = Option<(String, Option<(Query<Vec<HostOpView>>, Subscription)>)>;

impl PlanView {
    pub(crate) fn ensure_host_ops(&mut self, host_id: &str, cx: &mut Context<Self>) {
        if self
            .panel
            .host_ops
            .as_ref()
            .is_some_and(|(held, _)| held == host_id)
        {
            return;
        }
        let query = if host_id.is_empty() {
            None
        } else {
            let args = HostIdArgs {
                id: host_id.to_string(),
            };
            watched!(bridge::HOSTS_SERVICE_OPS, &(args,), cx)
        };
        self.panel.host_ops = Some((host_id.to_string(), query));
    }

    /// The list under one branch row; nothing when every op of it finished.
    pub(crate) fn host_ops(
        &self,
        host_id: &str,
        code_repo_id: &str,
        branch: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (held, query) = self.panel.host_ops.as_ref()?;
        if held != host_id {
            return None;
        }
        let data = query.as_ref()?.0.state(cx).data?.clone();
        let rows: Vec<AnyElement> = data
            .iter()
            .filter(|o| o.repo_id == code_repo_id && o.branch == branch && o.state != "done")
            .map(|o| {
                let id = format!("{}-{}", o.created_ms, o.op_id);
                let args = [
                    ("op", o.op.as_str().into()),
                    ("branch", o.branch.as_str().into()),
                ];
                let title = t(cx, space::HOSTS_OPS_ROW_LABEL, &args);
                let queued = o.replayed.then(|| {
                    let label = t(cx, space::HOSTS_OPS_QUEUED_LABEL, &[]);
                    let chip = badge(SharedString::from(format!("host-op-queued-{id}")));
                    mark("host-op-queued", div().child(chip.label(label)))
                });
                let running = (o.state == "running").then(|| {
                    badge(SharedString::from(format!("host-op-running-{id}"))).label(t(
                        cx,
                        common::STATE_RUNNING_STATUS,
                        &[],
                    ))
                });
                let reason = (!o.reason.is_empty()).then(|| {
                    let body = div()
                        .w_full()
                        .text_color(colours::ERROR.hsla())
                        .child(text(o.reason.clone()));
                    mark("host-op-reason", body)
                });
                let row = div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(Space::S4.px())
                    .pad_x(Space::S4)
                    .text_scale(TextSize::Sm)
                    .child(text(title))
                    .children(queued)
                    .children(running)
                    .children(reason);
                mark("host-op", row)
                    .data("run-state", o.state.clone())
                    .into_any_element()
            })
            .collect();
        (!rows.is_empty()).then(|| {
            mark(
                "host-ops",
                div().flex().flex_col().gap_by(Space::S2).children(rows),
            )
            .into_any_element()
        })
    }
}
