//! The last committed object: the other tabs on it read their rows again.

use gpui::{Context, EntityId, Global, Subscription};

struct Committed {
    connection_id: String,
    path: String,
    by: EntityId,
}

impl Global for Committed {}

/// Runs `reload` when another view commits to the object `target` names.
pub(crate) fn observe<V: 'static>(
    cx: &mut Context<V>,
    target: fn(&V) -> (&str, &str),
    reload: fn(&mut V, &mut Context<V>),
) -> Subscription {
    cx.observe_global::<Committed>(move |view, cx| {
        let me = cx.entity_id();
        let (connection_id, path) = target(view);
        let stale = cx
            .try_global::<Committed>()
            .is_some_and(|c| c.by != me && c.connection_id == connection_id && c.path == path);
        if stale {
            reload(view, cx);
        }
    })
}

pub(crate) fn announce<V: 'static>(connection_id: &str, path: &str, cx: &mut Context<V>) {
    let committed = Committed {
        connection_id: connection_id.to_owned(),
        path: path.to_owned(),
        by: cx.entity_id(),
    };
    cx.set_global(committed);
}
