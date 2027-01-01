//! A transport whose links carry one planned fault each: cut, truncate, half close, partition or a
//! flipped byte, with jitter and a capped read speed. Delays are timers the stream polls.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker, ready};
use std::time::Duration;

use fastrand::Rng;
use kira_base::clock::deadline;
use kira_base::sync::lock;
use kira_runner_proto::transport::{ByteStream, Closing, Dial, Dialed, Link, Transport};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::{Instant, Sleep, sleep_until};
use tokio_util::sync::CancellationToken;

/// Where a random plan places its fault: the byte count a short session moves in each direction. A
/// fault beyond what the session sends never fires.
const WRITE_SPAN: usize = 384;
const READ_SPAN: usize = 2048;
const SCRATCH: usize = 32 << 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Fault {
    #[default]
    None,
    /// Closes the link in the middle of a frame.
    Cut,
    /// Swallows the rest of one write, then closes: the peer sees a cut frame.
    Truncate,
    /// Closes the write side only.
    HalfClose,
    /// Blocks both directions for `hold`, then resumes or drops.
    Partition,
    /// Flips one byte.
    Flip,
}

/// The one fault a link carries. Jitter and read rate shape every operation on it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Plan {
    pub fault: Fault,
    /// The fault fires in the client's write direction, else in its read direction.
    pub on_write: bool,
    /// Bytes through that direction before it fires; the flipped offset for [`Fault::Flip`].
    pub after: usize,
    /// [`Fault::Partition`]: how long both directions block.
    pub hold: Duration,
    /// [`Fault::Partition`]: close the link when the hold ends.
    pub drop_after: bool,
    /// Each operation first waits a random time up to this.
    pub jitter: Duration,
    /// Bytes per second the client reads at most; zero is unlimited.
    pub read_rate: usize,
}

impl Plan {
    /// Draws a plan of `fault` from `rng`.
    pub fn random(rng: &mut Rng, fault: Fault) -> Self {
        let on_write = matches!(fault, Fault::HalfClose | Fault::Truncate) || rng.bool();
        let mut plan = Self {
            fault,
            on_write,
            after: rng.usize(0..if on_write { WRITE_SPAN } else { READ_SPAN }),
            ..Self::default()
        };
        if fault == Fault::Partition {
            plan.hold = Duration::from_millis(rng.u64(10..200));
            plan.drop_after = rng.bool();
        }
        plan
    }
}

/// What both directions and the transport share about one link.
#[derive(Default)]
struct State {
    link: Option<Link>,
    fired: bool,
    /// A partition: both directions block until then.
    until: Option<Instant>,
    drop_after: bool,
    read_waker: Option<Waker>,
    write_waker: Option<Waker>,
}

impl State {
    fn wake(&mut self) {
        for waker in [self.read_waker.take(), self.write_waker.take()]
            .into_iter()
            .flatten()
        {
            waker.wake();
        }
    }

    /// Ends the link without a wait; both directions then see it gone.
    fn kill(&mut self) {
        self.link = None;
        self.wake();
    }

    fn partition(&mut self, plan: Plan) {
        self.until = Some(deadline(plan.hold));
        self.drop_after = plan.drop_after;
        // A direction waiting on the inner link must arm the timer that may drop it.
        self.wake();
    }
}

type Shared = Arc<Mutex<State>>;

#[derive(Default)]
struct Totals {
    read: u64,
    written: u64,
}

/// Wraps an inner transport. A clone shares the counts, so a test keeps one and hands one to the
/// client.
#[derive(Clone)]
pub struct FaultyTransport(Arc<Faulty>);

struct Faulty {
    inner: Box<dyn Transport>,
    name: String,
    plans: Box<dyn Fn(usize) -> Plan + Send + Sync>,
    seed: u64,
    links: Mutex<Vec<Shared>>,
    totals: Arc<Mutex<Totals>>,
}

impl FaultyTransport {
    /// `plans` gives the plan of the n-th dial, counted from 0; `seed` seeds the jitter.
    pub fn new(
        inner: impl Transport + 'static,
        seed: u64,
        plans: impl Fn(usize) -> Plan + Send + Sync + 'static,
    ) -> Self {
        Self(Arc::new(Faulty {
            name: format!("fault:{}", inner.name()),
            inner: Box::new(inner),
            plans: Box::new(plans),
            seed,
            links: Mutex::new(Vec::new()),
            totals: Arc::default(),
        }))
    }

    /// The first `faulty` dials carry a random fault of one of `kinds`; later dials are clean, so a
    /// session always converges. `jitter` applies to every link.
    pub fn random(
        inner: impl Transport + 'static,
        mut rng: Rng,
        faulty: usize,
        jitter: Duration,
        kinds: &[Fault],
    ) -> Self {
        let kinds = kinds.to_vec();
        let seed = rng.u64(..);
        let rng = Mutex::new(rng);
        Self::new(inner, seed, move |dial| {
            let mut rng = lock(&rng);
            let mut plan = Plan::default();
            if dial < faulty && !kinds.is_empty() {
                let fault = kinds[rng.usize(0..kinds.len())];
                plan = Plan::random(&mut rng, fault);
            }
            plan.jitter = jitter;
            plan
        })
    }

    /// How many links were opened.
    pub fn dials(&self) -> usize {
        lock(&self.0.links).len()
    }

    /// How many links delivered their fault.
    pub fn fired(&self) -> usize {
        lock(&self.0.links)
            .iter()
            .filter(|link| lock(link).fired)
            .count()
    }

    /// Bytes read from and written to every link so far.
    pub fn bytes(&self) -> (u64, u64) {
        let totals = lock(&self.0.totals);
        (totals.read, totals.written)
    }

    /// Closes the newest link from outside, as a dead network would.
    pub fn cut_last(&self) {
        if let Some(link) = lock(&self.0.links).last() {
            lock(link).kill();
        }
    }
}

impl Transport for FaultyTransport {
    fn dial<'a>(&'a self, cancel: &'a CancellationToken) -> Dial<'a> {
        Box::pin(async move {
            let Dialed { link, driver } = self.0.inner.dial(cancel).await?;
            let shared = Arc::new(Mutex::new(State {
                link: Some(link),
                ..State::default()
            }));
            let dial = {
                let mut links = lock(&self.0.links);
                links.push(Arc::clone(&shared));
                links.len() - 1
            };
            let link = FaultyLink {
                plan: (self.0.plans)(dial),
                rng: Rng::with_seed(self.0.seed.wrapping_add(dial as u64)),
                shared,
                totals: Arc::clone(&self.0.totals),
                read: Direction::default(),
                write: Direction::default(),
                held: Vec::new(),
                job: None,
                half_closed: false,
            };
            Ok(Dialed {
                link: Box::new(link),
                driver,
            })
        })
    }

    fn name(&self) -> &str {
        &self.0.name
    }
}

#[derive(Default)]
struct Direction {
    sleep: Option<Pin<Box<Sleep>>>,
    /// The operation in progress already waited its jitter.
    waited: bool,
    /// Owed to the read rate.
    pace: Duration,
    /// Bytes through so far.
    moved: usize,
}

/// A write the fault cut short: its prefix still goes out, then the fault acts.
struct Job {
    prefix: Vec<u8>,
    sent: usize,
    len: usize,
}

struct FaultyLink {
    plan: Plan,
    rng: Rng,
    shared: Shared,
    totals: Arc<Mutex<Totals>>,
    read: Direction,
    write: Direction,
    /// Read before a partition, delivered after it.
    held: Vec<u8>,
    job: Option<Job>,
    half_closed: bool,
}

fn gone() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "fault: link closed")
}

/// Waits out a partition, then the operation's jitter and what the read rate owes.
fn gate(
    cx: &mut Context<'_>,
    shared: &Shared,
    direction: &mut Direction,
    rng: &mut Rng,
    jitter: Duration,
) -> Poll<()> {
    loop {
        if let Some(sleep) = &mut direction.sleep {
            ready!(sleep.as_mut().poll(cx));
            direction.sleep = None;
        }
        {
            let mut state = lock(shared);
            if let Some(until) = state.until {
                if until > deadline(Duration::ZERO) {
                    direction.sleep = Some(Box::pin(sleep_until(until)));
                    continue;
                }
                state.until = None;
                if state.drop_after {
                    state.kill();
                }
            }
        }
        if !direction.waited {
            direction.waited = true;
            let mut wait = std::mem::take(&mut direction.pace);
            let most = u64::try_from(jitter.as_nanos()).unwrap_or(u64::MAX);
            if most > 0 {
                wait += Duration::from_nanos(rng.u64(0..=most));
            }
            if !wait.is_zero() {
                direction.sleep = Some(Box::pin(sleep_until(deadline(wait))));
                continue;
            }
        }
        return Poll::Ready(());
    }
}

impl AsyncRead for FaultyLink {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        into: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        ready!(gate(
            cx,
            &this.shared,
            &mut this.read,
            &mut this.rng,
            this.plan.jitter
        ));
        if !this.held.is_empty() {
            let take = this.held.len().min(into.remaining());
            into.put_slice(&this.held[..take]);
            this.held.drain(..take);
            this.read.waited = false;
            return Poll::Ready(Ok(()));
        }
        let plan = this.plan;
        let mut limit = into.remaining().min(SCRATCH);
        if plan.read_rate > 0 {
            limit = limit.min((plan.read_rate / 10).max(1));
        }
        let mut scratch = vec![0; limit];
        let mut read = ReadBuf::new(&mut scratch);
        {
            let mut state = lock(&this.shared);
            state.read_waker = Some(cx.waker().clone());
            let Some(link) = state.link.as_mut() else {
                return Poll::Ready(Err(gone()));
            };
            ready!(Pin::new(link).poll_read(cx, &mut read))?;
        }
        this.read.waited = false;
        let count = read.filled().len();
        if count == 0 {
            return Poll::Ready(Ok(()));
        }
        scratch.truncate(count);
        let before = this.read.moved;
        this.read.moved += count;
        lock(&this.totals).read += count as u64;
        if plan.read_rate > 0 {
            this.read.pace = Duration::from_secs_f64(count as f64 / plan.read_rate as f64);
        }
        let mut state = lock(&this.shared);
        let armed = !state.fired && !plan.on_write;
        match plan.fault {
            Fault::Flip if armed && plan.after >= before && plan.after < before + count => {
                state.fired = true;
                scratch[plan.after - before] ^= 0x5a;
            }
            Fault::Cut | Fault::Truncate | Fault::HalfClose
                if armed && before + count > plan.after =>
            {
                state.fired = true;
                state.kill();
            }
            Fault::Partition if armed && before + count > plan.after => {
                state.fired = true;
                state.partition(plan);
                drop(state);
                // The bytes arrive once the partition is over.
                this.held = scratch;
                return Pin::new(this).poll_read(cx, into);
            }
            _ => {}
        }
        into.put_slice(&scratch);
        Poll::Ready(Ok(()))
    }
}

impl FaultyLink {
    /// One write to the inner link, counted.
    fn send(&mut self, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let mut state = lock(&self.shared);
        state.write_waker = Some(cx.waker().clone());
        let Some(link) = state.link.as_mut() else {
            return Poll::Ready(Err(gone()));
        };
        let sent = ready!(Pin::new(link).poll_write(cx, bytes))?;
        self.write.moved += sent;
        lock(&self.totals).written += sent as u64;
        Poll::Ready(Ok(sent))
    }

    /// Sends the prefix of a cut write, then closes what the fault closes.
    fn finish(&mut self, cx: &mut Context<'_>, mut job: Job) -> Poll<io::Result<usize>> {
        while job.sent < job.prefix.len() {
            match self.send(cx, &job.prefix[job.sent..]) {
                Poll::Ready(Ok(0)) | Poll::Ready(Err(_)) => break,
                Poll::Ready(Ok(sent)) => job.sent += sent,
                Poll::Pending => {
                    self.job = Some(job);
                    return Poll::Pending;
                }
            }
        }
        self.write.waited = false;
        match self.plan.fault {
            Fault::Truncate => {
                lock(&self.shared).kill();
                Poll::Ready(Ok(job.len))
            }
            Fault::HalfClose => {
                let mut state = lock(&self.shared);
                if let Some(link) = state.link.as_mut()
                    && Pin::new(link).poll_shutdown(cx).is_pending()
                {
                    drop(state);
                    self.job = Some(job);
                    return Poll::Pending;
                }
                self.half_closed = true;
                Poll::Ready(Err(gone()))
            }
            _ => {
                lock(&self.shared).kill();
                Poll::Ready(Err(gone()))
            }
        }
    }
}

impl AsyncWrite for FaultyLink {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if let Some(job) = this.job.take() {
            return this.finish(cx, job);
        }
        ready!(gate(
            cx,
            &this.shared,
            &mut this.write,
            &mut this.rng,
            this.plan.jitter
        ));
        if this.half_closed {
            return Poll::Ready(Err(gone()));
        }
        let plan = this.plan;
        let before = this.write.moved;
        let armed = plan.on_write && !lock(&this.shared).fired;
        // Where the fault falls inside this write.
        let at = plan.after.saturating_sub(before).min(bytes.len());
        let crossed = armed && before + bytes.len() > plan.after;
        match plan.fault {
            Fault::Cut | Fault::Truncate | Fault::HalfClose if crossed => {
                lock(&this.shared).fired = true;
                let job = Job {
                    prefix: bytes[..at].to_vec(),
                    sent: 0,
                    len: bytes.len(),
                };
                return this.finish(cx, job);
            }
            Fault::Partition if crossed => {
                {
                    let mut state = lock(&this.shared);
                    state.fired = true;
                    state.partition(plan);
                }
                if at == 0 {
                    return Pin::new(this).poll_write(cx, bytes);
                }
                this.write.waited = false;
                return this.send(cx, &bytes[..at]);
            }
            Fault::Flip if crossed && plan.after >= before => {
                let mut flipped = bytes.to_vec();
                flipped[at] ^= 0x5a;
                let sent = ready!(this.send(cx, &flipped))?;
                if sent > at {
                    lock(&this.shared).fired = true;
                }
                this.write.waited = false;
                return Poll::Ready(Ok(sent));
            }
            _ => {}
        }
        let sent = ready!(this.send(cx, bytes))?;
        this.write.waited = false;
        Poll::Ready(Ok(sent))
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match lock(&self.shared).link.as_mut() {
            Some(link) => Pin::new(link).poll_flush(cx),
            // A truncated write reported success; the next write fails.
            None => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match lock(&self.shared).link.as_mut() {
            Some(link) => Pin::new(link).poll_shutdown(cx),
            None => Poll::Ready(Ok(())),
        }
    }
}

impl ByteStream for FaultyLink {
    fn close(self: Box<Self>) -> Closing {
        match lock(&self.shared).link.take() {
            Some(link) => link.close(),
            None => Box::pin(std::future::ready(())),
        }
    }
}

impl Drop for FaultyLink {
    // The transport keeps the shared state for its counts, so the link must not stay in it.
    fn drop(&mut self) {
        lock(&self.shared).kill();
    }
}
