//! Requests over a backend stream (the engine, the git graph): one request table and one reader
//! per stream. A protocol says how a message reads; the table routes answers, cancels a dropped
//! request and fails what waits when the stream ends. The next request then opens a new stream.

use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{AppContext as _, Context, EventEmitter, Task};
use kira_backend::message::StreamName;
use kira_backend::{CallError, Stream};
use kira_query::client;

/// What one inbound message is.
pub enum Inbound<T> {
    /// Answers request `id`; `last` ends it.
    Reply {
        id: u64,
        item: T,
        last: bool,
    },
    /// Belongs to no request.
    Push(T),
    Ignored,
    /// The stream cannot be read further: it closes.
    Broken,
}

pub trait StreamProtocol: 'static {
    type Item: Send + 'static;
    const NAME: StreamName;

    /// Runs off the UI thread: a data frame can be large.
    fn decode(message: Vec<u8>) -> Inbound<Self::Item>;

    /// The message that stops request `id`, when the protocol has one.
    fn cancel(id: u64) -> Option<Vec<u8>>;
}

pub enum StreamSignal<T> {
    Push(T),
    /// Every waiting request failed; what only pushes feed must be read again.
    Closed,
}

/// The stream ended before the request did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamClosed;

impl std::fmt::Display for StreamClosed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the stream closed before the request was answered")
    }
}

impl std::error::Error for StreamClosed {}

enum Answer<T> {
    Item(T),
    End,
}

type Table<T> = Rc<RefCell<HashMap<u64, async_channel::Sender<Answer<T>>>>>;

struct Link {
    /// Drained by the writer task: a full send queue of the backend never blocks the UI.
    outbound: async_channel::Sender<Vec<u8>>,
    _reader: Task<()>,
}

/// The stream of one protocol. Keep it in an entity for the app's life.
pub struct Streams<P: StreamProtocol> {
    table: Table<P::Item>,
    link: Option<Link>,
    next: u64,
    protocol: PhantomData<P>,
}

impl<P: StreamProtocol> EventEmitter<StreamSignal<P::Item>> for Streams<P> {}

impl<P: StreamProtocol> Default for Streams<P> {
    fn default() -> Self {
        Self {
            table: Table::default(),
            link: None,
            next: 0,
            protocol: PhantomData,
        }
    }
}

impl<P: StreamProtocol> Streams<P> {
    /// Sends `message(id)` on the stream, opening it first when there is none.
    pub fn request(
        &mut self,
        message: impl FnOnce(u64) -> Vec<u8>,
        cx: &mut Context<Self>,
    ) -> Result<Request<P>, CallError> {
        let outbound = match &self.link {
            Some(link) if !link.outbound.is_closed() => link.outbound.clone(),
            _ => self.open(cx)?,
        };
        self.next += 1;
        let id = self.next;
        let (tx, replies) = async_channel::unbounded();
        self.table.borrow_mut().insert(id, tx);
        // A closed writer means the reader is about to fail this request.
        outbound.try_send(message(id)).ok();
        Ok(Request {
            id,
            replies,
            table: self.table.clone(),
            outbound,
        })
    }

    /// Opens the stream ahead of any request, so what the far side pushes on its own arrives.
    pub fn connect(&mut self, cx: &mut Context<Self>) -> Result<(), CallError> {
        if self
            .link
            .as_ref()
            .is_none_or(|link| link.outbound.is_closed())
        {
            self.open(cx)?;
        }
        Ok(())
    }

    fn open(
        &mut self,
        cx: &mut Context<Self>,
    ) -> Result<async_channel::Sender<Vec<u8>>, CallError> {
        // What an earlier stream left waiting gets no answer on this one.
        self.table.borrow_mut().clear();
        let stream: Arc<Stream> = Arc::new(client::open_stream(P::NAME, cx)?);
        let (outbound, queued) = async_channel::unbounded::<Vec<u8>>();
        let writer = stream.clone();
        cx.background_spawn(async move {
            while let Ok(message) = queued.recv().await {
                if writer.send(message).is_err() {
                    queued.close();
                }
            }
        })
        .detach();
        let _reader = cx.spawn(async move |this, cx| {
            while let Some(message) = stream.recv().await {
                let inbound = cx.background_spawn(async move { P::decode(message) }).await;
                let Ok(broken) = this.update(cx, |this, cx| this.route(inbound, cx)) else {
                    return;
                };
                if broken {
                    break;
                }
            }
            this.update(cx, Self::closed).ok();
        });
        self.link = Some(Link {
            outbound: outbound.clone(),
            _reader,
        });
        Ok(outbound)
    }

    /// True when the stream must close.
    fn route(&mut self, inbound: Inbound<P::Item>, cx: &mut Context<Self>) -> bool {
        match inbound {
            Inbound::Reply { id, item, last } => {
                let mut table = self.table.borrow_mut();
                // A cancelled request drops its late answers here.
                if let Some(waiting) = table.get(&id) {
                    waiting.try_send(Answer::Item(item)).ok();
                    if last {
                        waiting.try_send(Answer::End).ok();
                        table.remove(&id);
                    }
                }
            }
            Inbound::Push(item) => cx.emit(StreamSignal::Push(item)),
            Inbound::Ignored => {}
            Inbound::Broken => return true,
        }
        false
    }

    fn closed(&mut self, cx: &mut Context<Self>) {
        self.table.borrow_mut().clear();
        cx.emit(StreamSignal::Closed);
        self.link = None;
    }
}

/// One request in flight. Dropping it before its end cancels it.
#[must_use = "dropping a request cancels it"]
pub struct Request<P: StreamProtocol> {
    id: u64,
    replies: async_channel::Receiver<Answer<P::Item>>,
    table: Table<P::Item>,
    outbound: async_channel::Sender<Vec<u8>>,
}

impl<P: StreamProtocol> Request<P> {
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The next answer; `None` once the request ended.
    pub async fn next(&self) -> Result<Option<P::Item>, StreamClosed> {
        match self.replies.recv().await {
            Ok(Answer::Item(item)) => Ok(Some(item)),
            Ok(Answer::End) => Ok(None),
            Err(_) => Err(StreamClosed),
        }
    }

    /// A follow-up message of this request, such as credit.
    pub fn send(&self, message: Vec<u8>) {
        self.outbound.try_send(message).ok();
    }
}

impl<P: StreamProtocol> Drop for Request<P> {
    fn drop(&mut self) {
        if self.table.borrow_mut().remove(&self.id).is_some()
            && let Some(cancel) = P::cancel(self.id)
        {
            self.outbound.try_send(cancel).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui::TestAppContext;
    use kira_backend::Backend;
    use kira_backend::fake::{Fake, FakeStream};

    use super::*;

    /// `<id> <text>`; a trailing `.` ends the request.
    struct Lines;

    impl StreamProtocol for Lines {
        type Item = String;
        const NAME: StreamName = StreamName::Engine;

        fn decode(message: Vec<u8>) -> Inbound<String> {
            let text = String::from_utf8_lossy(&message).into_owned();
            match text.split_once(' ') {
                Some((id, item)) => Inbound::Reply {
                    id: id.parse().unwrap_or_default(),
                    item: item.to_owned(),
                    last: item.ends_with('.'),
                },
                None => Inbound::Push(text),
            }
        }

        fn cancel(id: u64) -> Option<Vec<u8>> {
            Some(format!("cancel {id}").into_bytes())
        }
    }

    fn sent(stream: &FakeStream) -> Vec<String> {
        std::iter::from_fn(|| stream.received.try_recv().ok())
            .map(|message| String::from_utf8_lossy(&message).into_owned())
            .collect()
    }

    /// Routing, cancel on drop against a finished request, the stream ending and the reopen.
    #[gpui::test]
    async fn requests_over_one_stream(cx: &mut TestAppContext) {
        let fake = Fake::new();
        let backend: Arc<dyn Backend> = fake.clone();
        cx.update(|cx| client::install(backend, cx));
        let streams = cx.new(|_| Streams::<Lines>::default());
        let ask = |cx: &mut TestAppContext| {
            streams
                .update(cx, |s, cx| {
                    s.request(|id| format!("ask {id}").into_bytes(), cx)
                })
                .expect("the stream opens")
        };
        let (first, second, third) = (ask(cx), ask(cx), ask(cx));
        cx.run_until_parked();
        let stream = fake.streams().try_recv().expect("one stream");
        assert!(fake.streams().try_recv().is_err());
        assert_eq!(sent(&stream), ["ask 1", "ask 2", "ask 3"]);

        for line in ["2 b.", "1 a", "1 z."] {
            stream.send(line.into()).expect("open");
        }
        cx.run_until_parked();
        assert_eq!(second.next().await, Ok(Some("b.".into())));
        assert_eq!(second.next().await, Ok(None));
        assert_eq!(first.next().await, Ok(Some("a".into())));
        drop((first, second));
        cx.run_until_parked();
        assert!(sent(&stream).is_empty(), "both had ended");

        let fourth = ask(cx);
        drop(fourth);
        cx.run_until_parked();
        assert_eq!(sent(&stream), ["ask 4", "cancel 4"]);

        drop(stream);
        cx.run_until_parked();
        assert_eq!(third.next().await, Err(StreamClosed));
        let _again = ask(cx);
        cx.run_until_parked();
        assert_eq!(
            sent(&fake.streams().try_recv().expect("reopened")),
            ["ask 5"]
        );
    }
}
