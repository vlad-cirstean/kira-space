//! The attach stream of a session: the journal's records from a number on, then live records as
//! they become durable. Only durable records are sent, so a client never holds a record whose
//! number a crashed daemon would reuse.

use std::fmt;
use std::io;
use std::sync::Arc;
use std::time::Duration;

use kira_base::sync::lock;
use kira_runner_journal::{GapReason, Kind, Reader, Record, decode_gap, encode_gap};
use kira_runner_proto::encode_frame;
use kira_runner_proto::message::{
    DETACH_AHEAD, DETACH_EXITED, DETACH_SUPERSEDED, Detached, Message, Record as RecordFrame,
};
use tokio::io::{AsyncWrite, AsyncWriteExt as _};
use tokio_util::sync::CancellationToken;

use crate::session::Session;

/// Bounds the writes of a cancelled stream: a consumer that stopped reading must not pin it.
const DETACH_GRACE: Duration = Duration::from_secs(2);
/// The records of one read from the tail or the journal.
const BATCH: usize = 256;
/// Frames are gathered to this size before they are written.
const CHUNK: usize = 32 << 10;

#[derive(Debug)]
pub enum AttachError {
    /// A newer attach of the same session replaced this one.
    Superseded,
    /// An older link of the same client sent this after a newer one attached.
    Stale,
    /// The first number asked for is past the journal.
    Ahead,
    Cancelled,
    Journal,
    Write(io::Error),
}

impl fmt::Display for AttachError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Superseded => "runner: attach superseded",
            Self::Stale => "runner: stale attach",
            Self::Ahead => "runner: attach from a seq the journal never reached",
            Self::Cancelled => "runner: attach cancelled",
            Self::Journal => "runner: journal not read",
            Self::Write(error) => return write!(f, "runner: attach write: {error}"),
        })
    }
}

impl std::error::Error for AttachError {}

enum Pending {
    /// Nothing durable past the next number yet.
    Wait,
    Tail(Vec<Arc<Record>>),
    /// Read the journal up to this number.
    Journal(u64),
    /// Everything through the exit was delivered.
    Done,
    Ahead,
}

struct Sink<'a, W: ?Sized> {
    session: &'a str,
    to: &'a mut W,
    buffer: Vec<u8>,
    /// Cancelled by the caller or by a newer attach.
    ended: CancellationToken,
}

impl<W: AsyncWrite + Unpin + ?Sized> Sink<'_, W> {
    async fn record(&mut self, record: &Record) -> Result<(), AttachError> {
        self.frame(Message::from(RecordFrame {
            session: self.session.to_owned(),
            kind: record.kind as u8,
            seq: record.seq,
            payload: record.payload.clone(),
            ..RecordFrame::default()
        }))?;
        if self.buffer.len() >= CHUNK {
            self.flush().await?;
        }
        Ok(())
    }

    fn frame(&mut self, message: Message) -> Result<(), AttachError> {
        let frame = encode_frame(&message)
            .map_err(|_| AttachError::Write(io::ErrorKind::InvalidData.into()))?;
        self.buffer.extend_from_slice(&frame);
        Ok(())
    }

    async fn detached(&mut self, reason: &str) -> Result<(), AttachError> {
        self.frame(Message::from(Detached {
            session: self.session.to_owned(),
            reason: reason.to_owned(),
            ..Detached::default()
        }))?;
        self.flush().await
    }

    async fn flush(&mut self) -> Result<(), AttachError> {
        if self.buffer.is_empty() {
            return Ok(());
        }
        let to = &mut *self.to;
        let buffer = &self.buffer;
        let write = async move {
            to.write_all(buffer).await?;
            to.flush().await
        };
        tokio::pin!(write);
        let written = tokio::select! {
            written = &mut write => written,
            () = self.ended.cancelled() => tokio::time::timeout(DETACH_GRACE, write)
                .await
                .unwrap_or_else(|_| Err(io::ErrorKind::TimedOut.into())),
        };
        self.buffer.clear();
        written.map_err(AttachError::Write)
    }
}

impl Session {
    /// Streams the records from number `from` to `to` as `Record` frames. It returns after the
    /// exit record and a `Detached{exited}` frame, or when `stop` is cancelled, or when a newer
    /// attach replaces it. `owner` names the client: an attach from the same owner on an older
    /// link `generation` than the last accepted one is stale and leaves the live stream alone.
    pub async fn attach<W>(
        &self,
        to: &mut W,
        from: u64,
        owner: &str,
        generation: u64,
        stop: &CancellationToken,
    ) -> Result<(), AttachError>
    where
        W: AsyncWrite + Unpin + ?Sized,
    {
        let ended = stop.child_token();
        let superseded = CancellationToken::new();
        let number = {
            let mut state = lock(&self.state);
            if !owner.is_empty() && owner == state.seen_owner && generation < state.seen_gen {
                return Err(AttachError::Stale);
            }
            owner.clone_into(&mut state.seen_owner);
            state.seen_gen = generation;
            state.attaches += 1;
            let number = state.attaches;
            if let Some((_, old)) = state.attached.replace((number, superseded.clone())) {
                old.cancel();
            }
            number
        };
        let mut sink = Sink {
            session: self.id(),
            to,
            buffer: Vec::new(),
            ended: ended.clone(),
        };
        let result = {
            let stream = self.stream(&mut sink, from.max(1), &ended);
            tokio::pin!(stream);
            tokio::select! {
                result = &mut stream => result,
                () = superseded.cancelled() => {
                    // Lets a write in progress end within its grace.
                    ended.cancel();
                    stream.await
                }
            }
        };
        {
            let mut state = lock(&self.state);
            if state
                .attached
                .as_ref()
                .is_some_and(|(live, _)| *live == number)
            {
                state.attached = None;
            }
        }
        if superseded.is_cancelled() {
            drop(sink.detached(DETACH_SUPERSEDED).await);
            return Err(AttachError::Superseded);
        }
        if matches!(result, Err(AttachError::Ahead)) {
            drop(sink.detached(DETACH_AHEAD).await);
        }
        result
    }

    fn pending(&self, next: u64) -> Pending {
        let state = lock(&self.state);
        if next > state.last + 1 {
            return Pending::Ahead;
        }
        if next > state.durable {
            if state.exit.is_some() && state.durable >= state.last {
                return Pending::Done;
            }
            return Pending::Wait;
        }
        let records = state.tail.from(next, state.durable, BATCH);
        if records.is_empty() {
            return Pending::Journal(state.durable);
        }
        Pending::Tail(records)
    }

    async fn stream<W>(
        &self,
        sink: &mut Sink<'_, W>,
        mut next: u64,
        ended: &CancellationToken,
    ) -> Result<(), AttachError>
    where
        W: AsyncWrite + Unpin + ?Sized,
    {
        // Once a retention gap is sent, output older than the repaint window stays out of every
        // later batch too, however the batches split.
        let mut skip_below = 0;
        let mut changed = self.changed.subscribe();
        loop {
            if ended.is_cancelled() {
                return Err(AttachError::Cancelled);
            }
            changed.mark_unchanged();
            match self.pending(next) {
                Pending::Ahead => return Err(AttachError::Ahead),
                Pending::Done => return sink.detached(DETACH_EXITED).await,
                Pending::Wait => {
                    tokio::select! {
                        changed = changed.changed() => changed.map_err(|_| AttachError::Cancelled)?,
                        () = ended.cancelled() => return Err(AttachError::Cancelled),
                    }
                    continue;
                }
                Pending::Journal(limit) => {
                    next = self
                        .replay(sink, next, limit, &mut skip_below, ended)
                        .await?;
                }
                Pending::Tail(records) => {
                    for record in &records {
                        next = record.seq + 1;
                        if record.kind == Kind::Output && record.seq < skip_below {
                            continue;
                        }
                        sink.record(record).await?;
                    }
                }
            }
            sink.flush().await?;
        }
    }

    /// Sends the journal records from `next` to `limit` and returns the next number to serve.
    /// When retention deleted output the client has not seen, it sends the gap widened to the
    /// output still in the tail, not the whole kept history. Events always go out in full.
    async fn replay<W>(
        &self,
        sink: &mut Sink<'_, W>,
        next: u64,
        limit: u64,
        skip_below: &mut u64,
        ended: &CancellationToken,
    ) -> Result<u64, AttachError>
    where
        W: AsyncWrite + Unpin + ?Sized,
    {
        let repaint = lock(&self.state).tail.oldest_output().unwrap_or(0);
        let journal = Arc::clone(&self.journal);
        let mut reader = self
            .spawner()
            .blocking(move || journal.read(next))
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or(AttachError::Journal)?;
        loop {
            let batch;
            (reader, batch) = self
                .spawner()
                .blocking(move || read_batch(reader, limit))
                .await
                .map_err(|_| AttachError::Journal)?;
            let batch = batch?;
            let last = batch.len() < BATCH;
            for mut record in batch {
                if ended.is_cancelled() {
                    return Err(AttachError::Cancelled);
                }
                match record.kind {
                    Kind::Gap => {
                        if let Ok(mut gap) = decode_gap(&record.payload)
                            && gap.reason == GapReason::Retention
                            && repaint > gap.to + 1
                        {
                            gap.to = repaint - 1;
                            *skip_below = repaint;
                            record.payload = encode_gap(gap);
                        }
                    }
                    Kind::Output if record.seq < *skip_below => continue,
                    _ => {}
                }
                sink.record(&record).await?;
            }
            if last {
                return Ok(limit + 1);
            }
        }
    }
}

type Batch = Result<Vec<Record>, AttachError>;

/// Up to [`BATCH`] records not past `limit`; fewer means there are no more.
fn read_batch(mut reader: Reader, limit: u64) -> (Reader, Batch) {
    let mut records = Vec::new();
    while records.len() < BATCH {
        match reader.next_record() {
            Ok(Some(record)) if record.seq <= limit => records.push(record),
            Ok(_) => break,
            Err(_) => return (reader, Err(AttachError::Journal)),
        }
    }
    (reader, Ok(records))
}
