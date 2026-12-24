//! The last committed table: the other tabs on it read their rows again.

use gpui::{Context, EntityId, Global, Subscription};
use kira_studio::view_op::Move;

use super::DataView;

struct Committed {
    connection_id: String,
    path: String,
    by: EntityId,
}

impl Global for Committed {}

pub(super) fn observe(cx: &mut Context<DataView>) -> Subscription {
    cx.observe_global::<Committed>(|view, cx| {
        let me = cx.entity_id();
        let stale = cx.try_global::<Committed>().is_some_and(|c| {
            c.by != me && c.connection_id == view.connection_id && c.path == view.path
        });
        // A tab that never loaded, or lost its connection, reads when it is next able to.
        if stale && view.rows.is_some() && view.connected(cx) {
            view.load(Move::to(view.page_index, view.page_size), cx);
        }
    })
}

impl DataView {
    pub(super) fn announce_commit(&self, cx: &mut Context<Self>) {
        let committed = Committed {
            connection_id: self.connection_id.clone(),
            path: self.path.clone(),
            by: cx.entity_id(),
        };
        cx.set_global(committed);
    }
}
