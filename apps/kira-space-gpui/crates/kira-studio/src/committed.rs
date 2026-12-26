//! The write seam: every mutation goes out through [`mutate`], and the views on what it wrote read
//! their rows again.

use std::future::Future;

use gpui::{App, Context, EntityId, Global, Subscription};
use kira_backend::CallError;
use kira_core::behaviour::action::held;
use kira_wire::model::MutationRowOp;

use crate::data::{self, Scope};
use crate::engine::EngineError;

/// The last committed write. One value names all its targets: two globals set in one effect cycle
/// would reach observers as one.
struct Committed {
    connection_id: String,
    paths: Vec<String>,
    by: EntityId,
}

impl Global for Committed {}

/// Runs `reload` when another view commits to the object `target` names.
pub fn observe<V: 'static>(
    cx: &mut Context<V>,
    target: fn(&V) -> (&str, &str),
    reload: fn(&mut V, &mut Context<V>),
) -> Subscription {
    cx.observe_global::<Committed>(move |view, cx| {
        let me = cx.entity_id();
        let (connection_id, path) = target(view);
        let stale = cx.try_global::<Committed>().is_some_and(|c| {
            c.by != me && c.connection_id == connection_id && c.paths.iter().any(|p| p == path)
        });
        if stale {
            reload(view, cx);
        }
    })
}

/// Drops the cache of the first of `paths`, then tells every view on one of them, `by` excepted.
pub fn changed(
    by: EntityId,
    connection_id: String,
    paths: Vec<String>,
    scope: Option<Scope>,
    cx: &mut App,
) {
    let Some(first) = paths.first() else { return };
    let dropped = data::invalidate(&connection_id, first, scope, cx);
    cx.spawn(async move |cx| {
        // A failure leaves a cached page; the readers still have to read again.
        dropped.await.ok();
        cx.update(|cx| {
            cx.set_global(Committed {
                connection_id,
                paths,
                by,
            });
        });
    })
    .detach();
}

/// Commits `ops` for the view `by`. The write runs to its end whoever waits, and one that landed
/// reaches the views on `path` and on the listing above it.
pub fn mutate(
    by: EntityId,
    tab_id: &str,
    connection_id: &str,
    path: &str,
    ops: &[MutationRowOp],
    scope: Option<Scope>,
    cx: &mut App,
) -> impl Future<Output = Result<Result<i64, EngineError>, CallError>> + use<> {
    let reply = data::mutate(tab_id, connection_id, path, ops, cx);
    let connection_id = connection_id.to_owned();
    let mut paths = vec![path.to_owned()];
    paths.extend(path.rsplit_once('/').map(|(parent, _)| parent.to_owned()));
    held(cx, async move { Ok(reply.await) }, move |landed, cx| {
        if matches!(landed, Ok(Ok(_))) {
            changed(by, connection_id, paths, scope, cx);
        }
    })
}
