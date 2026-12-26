//! The last committed object: the other tabs on it read their rows again.

use gpui::{App, Context, EntityId, Global, Subscription};
use kira_studio::data::{self, Scope};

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
    announce_by(cx.entity_id(), connection_id, path, cx);
}

/// [`announce`] from outside the view `by`.
pub(crate) fn announce_by(by: EntityId, connection_id: &str, path: &str, cx: &mut App) {
    cx.set_global(Committed {
        connection_id: connection_id.to_owned(),
        path: path.to_owned(),
        by,
    });
}

/// For a write whose view closed before it landed: drops `path`'s cache, then announces `target`.
pub(crate) fn announce_dropped(
    by: EntityId,
    connection_id: String,
    path: &str,
    scope: Option<Scope>,
    target: String,
    cx: &mut App,
) {
    let dropped = data::invalidate(&connection_id, path, scope, cx);
    cx.spawn(async move |cx| {
        // A failure leaves a cached page; the readers still have to read again.
        dropped.await.ok();
        cx.update(|cx| announce_by(by, &connection_id, &target, cx));
    })
    .detach();
}
