//! Reads one walk of the commit graph into a view's rows: open, credit per applied page, end.

use std::sync::Arc;

use gpui::{AppContext as _, Context, Entity, Task};
use kira_core::streams::Streams;
use kira_query::error::error_text;
use kira_wire::gitrpc;

use crate::client::GitWindow;
use crate::graph_stream::{GraphMessage, GraphPlane, credit_message, open_message};
use crate::packed_stream::{PackedStream, Walk};
use crate::store::PackedChunk;

pub(crate) trait WalkSink: Sized + 'static {
    fn packed(&mut self) -> &mut PackedStream;

    /// Runs before `incoming` rows are appended.
    fn before_append(&mut self, _incoming: u32) {}

    /// Applies one page; false gives the walk up.
    fn walk_page(&mut self, walk: Walk, rows: Option<&PackedChunk>, cx: &mut Context<Self>)
    -> bool;

    /// The walk ended, or failed with why. Not called for one that was given up.
    fn walk_done(&mut self, outcome: Result<(), String>, cx: &mut Context<Self>);
}

pub(crate) fn rows_in(chunk: &PackedChunk) -> u32 {
    chunk.to.saturating_sub(chunk.from)
}

pub(crate) fn read_walk<T: WalkSink>(
    window: &Entity<GitWindow>,
    streams: &Entity<Streams<GraphPlane>>,
    params: gitrpc::GraphStreamParams,
    cx: &mut Context<T>,
) -> Task<()> {
    let ready = window.update(cx, |window, cx| window.when_ready(cx));
    let window_key = window.read(cx).window_key().to_owned();
    let streams = streams.clone();
    cx.spawn(async move |this, cx| {
        let request = match ready.await {
            Ok(()) => streams.update(cx, |streams, cx| {
                streams.request(|id| open_message(id, &window_key, &params), cx)
            }),
            Err(error) => Err(error),
        };
        let request = match request {
            Ok(request) => request,
            Err(error) => {
                let detail = error_text(&error);
                this.update(cx, |this, cx| this.walk_done(Err(detail), cx))
                    .ok();
                return;
            }
        };
        let outcome = loop {
            // A stream that closes ends the walk like its own end does.
            let Ok(Some(message)) = request.next().await else {
                break Ok(());
            };
            match message {
                GraphMessage::Page(page) => {
                    let walk = Walk {
                        remaining: page.chunk.remaining,
                        exhausted: page.chunk.exhausted,
                        source: page.chunk.source,
                    };
                    // A page appended to a shared store copies it: here, off the UI thread.
                    let incoming = page.rows.as_ref().map_or(0, rows_in);
                    let Ok(shared) = this.update(cx, |this, _| {
                        this.before_append(incoming);
                        this.packed().shared_store()
                    }) else {
                        return;
                    };
                    let copy = match &shared {
                        Some(shared) => {
                            let shared = shared.clone();
                            let copy = cx.background_spawn(async move {
                                let mut copy = (*shared).clone();
                                copy.reserve(incoming);
                                Arc::new(copy)
                            });
                            Some(copy.await)
                        }
                        None => None,
                    };
                    let applied = this.update(cx, |this, cx| {
                        if let (Some(of), Some(copy)) = (&shared, copy) {
                            this.packed().adopt(of, copy);
                        }
                        this.walk_page(walk, page.rows.as_ref(), cx)
                    });
                    match applied {
                        Ok(true) => request.send(credit_message(request.id())),
                        _ => return,
                    }
                }
                GraphMessage::End(None) => break Ok(()),
                GraphMessage::End(Some(error)) => break Err(error.message),
                GraphMessage::Unreadable(error) => break Err(error),
            }
        };
        this.update(cx, |this, cx| this.walk_done(outcome, cx)).ok();
    })
}
