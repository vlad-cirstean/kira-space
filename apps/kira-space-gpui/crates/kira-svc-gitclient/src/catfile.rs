//! Two long-lived `git cat-file` processes, `--batch-check` and `--batch`, one request at a time
//! each.

use std::ffi::OsString;
use std::fmt;
use std::io;
use std::os::unix::ffi::OsStringExt as _;
use std::path::PathBuf;
use std::sync::Arc;

use kira_service::Ctx;
use tokio::io::{
    AsyncBufRead, AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader,
};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

use crate::errors::{RunError, checked};
use crate::run::{Call, Input, Output, Process, Reader, Runner, Spec, Writer};

/// The largest blob [`Session::read`] returns unless the caller says otherwise.
pub const DEFAULT_MAX_BLOB: u64 = 10 << 20;

/// Failures in a row that refuse the next start.
const MAX_FAILURES: u32 = 3;

/// One found `cat-file --batch[-check]` header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectInfo {
    pub oid: String,
    pub kind: String,
    pub size: u64,
}

#[derive(Debug)]
pub enum CatError {
    /// Git could not resolve the revision: an answer, no fault of the process.
    Missing,
    /// The object is over the size limit; its bytes were not returned.
    TooLarge(ObjectInfo),
    /// A newline in a revision would answer twice; [`Session::read_one_shot`] takes it.
    InvalidRev,
    CircuitOpen,
    Cancelled,
    Io(io::Error),
    Protocol(String),
    Git(RunError),
}

impl fmt::Display for CatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("catfile: object missing"),
            Self::TooLarge(_) => f.write_str("catfile: blob exceeds the configured size gate"),
            Self::InvalidRev => f.write_str("catfile: rev contains a newline"),
            Self::CircuitOpen => {
                f.write_str("catfile: process failed 3 consecutive times, refusing to restart")
            }
            Self::Cancelled => f.write_str("context canceled"),
            Self::Io(error) => error.fmt(f),
            Self::Protocol(text) => f.write_str(text),
            Self::Git(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for CatError {}

impl From<io::Error> for CatError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<RunError> for CatError {
    fn from(error: RunError) -> Self {
        Self::Git(error)
    }
}

struct Live {
    process: Process,
    stdin: Writer,
    stdout: BufReader<Reader>,
}

#[derive(Default)]
struct Slot {
    live: Option<Live>,
    failures: u32,
}

pub struct Session {
    /// The session's own, so the processes outlive the request that started them.
    ctx: Ctx,
    closed: CancellationToken,
    runner: Arc<dyn Runner>,
    git: PathBuf,
    dir: PathBuf,
    max_blob: u64,
    check: Mutex<Slot>,
    batch: Mutex<Slot>,
}

const CHECK: &str = "--batch-check";
const BATCH: &str = "--batch";

/// The answer of `--batch` to one revision.
enum Object {
    Missing,
    TooLarge(ObjectInfo),
    Found(ObjectInfo, Vec<u8>),
}

impl Session {
    /// Nothing starts before the first request. `max_blob` 0 is [`DEFAULT_MAX_BLOB`].
    pub fn new(
        ctx: &Ctx,
        runner: Arc<dyn Runner>,
        git: PathBuf,
        dir: PathBuf,
        max_blob: u64,
    ) -> Self {
        let (ctx, closed) = ctx.detached().cancellable();
        Self {
            ctx,
            closed,
            runner,
            git,
            dir,
            max_blob: if max_blob == 0 {
                DEFAULT_MAX_BLOB
            } else {
                max_blob
            },
            check: Mutex::default(),
            batch: Mutex::default(),
        }
    }

    /// The slot's process, started when there is none. It is taken out for the request, so a
    /// request given up half way leaves no stream out of step.
    async fn take(&self, slot: &mut Slot, mode: &str) -> Result<Live, CatError> {
        if self.closed.is_cancelled() {
            return Err(CatError::Cancelled);
        }
        if let Some(live) = slot.live.take() {
            return Ok(live);
        }
        if slot.failures >= MAX_FAILURES {
            return Err(CatError::CircuitOpen);
        }
        let spec = Spec {
            dir: Some(self.dir.clone()),
            args: vec!["cat-file".into(), mode.into()],
            read_only: true,
            ..Spec::default()
        };
        let call = Call::new(self.ctx.clone());
        let started = self
            .runner
            .start(&call, &self.git, spec, Input::Piped)
            .await;
        let mut process = started.inspect_err(|_| slot.failures += 1)?;
        match (process.take_stdin(), process.take_stdout()) {
            (Some(stdin), Some(stdout)) => Ok(Live {
                process,
                stdin,
                stdout: BufReader::new(stdout),
            }),
            _ => {
                slot.failures += 1;
                Err(CatError::Protocol(
                    "catfile: the process has no pipes".to_owned(),
                ))
            }
        }
    }

    /// Puts the process back, or ends it: a cancel is not its fault, anything else counts.
    async fn settle<T>(
        &self,
        ctx: &Ctx,
        slot: &mut Slot,
        mut live: Live,
        result: Result<T, CatError>,
    ) -> Result<T, CatError> {
        match result {
            Ok(value) => {
                slot.failures = 0;
                slot.live = Some(live);
                Ok(value)
            }
            Err(error) => {
                live.process.close().await;
                if ctx.is_cancelled() || self.closed.is_cancelled() {
                    return Err(CatError::Cancelled);
                }
                slot.failures += 1;
                Err(error)
            }
        }
    }

    /// Writes `lines` while `read` reads: writing all of a large batch first fills both pipes.
    async fn exchange<T>(
        &self,
        ctx: &Ctx,
        stdin: &mut Writer,
        lines: &[u8],
        read: impl Future<Output = Result<T, CatError>>,
    ) -> Result<T, CatError> {
        let write = async {
            stdin.write_all(lines).await?;
            stdin.flush().await?;
            Ok::<_, CatError>(())
        };
        let io = async { tokio::try_join!(write, read).map(|((), value)| value) };
        tokio::select! {
            biased;
            () = ctx.cancelled() => Err(CatError::Cancelled),
            () = self.closed.cancelled() => Err(CatError::Cancelled),
            result = io => result,
        }
    }

    async fn check_lines(
        &self,
        ctx: &Ctx,
        lines: &[u8],
        count: usize,
    ) -> Result<Vec<Option<ObjectInfo>>, CatError> {
        let mut slot = self.check.lock().await;
        if ctx.is_cancelled() {
            return Err(CatError::Cancelled);
        }
        let mut live = self.take(&mut slot, CHECK).await?;
        let stdout = &mut live.stdout;
        let read = async {
            let mut found = Vec::with_capacity(count);
            for _ in 0..count {
                found.push(read_header(stdout).await?);
            }
            Ok(found)
        };
        let result = self.exchange(ctx, &mut live.stdin, lines, read).await;
        self.settle(ctx, &mut slot, live, result).await
    }

    /// Resolves `rev` with `--batch-check` alone.
    pub async fn check(&self, ctx: &Ctx, rev: impl AsRef<[u8]>) -> Result<ObjectInfo, CatError> {
        let line = line(rev.as_ref())?;
        let found = self.check_lines(ctx, &line, 1).await?;
        found.into_iter().next().flatten().ok_or(CatError::Missing)
    }

    /// Resolves `revs` in one round trip, in order; `None` for one git cannot resolve.
    pub async fn check_many<R: AsRef<[u8]>>(
        &self,
        ctx: &Ctx,
        revs: &[R],
    ) -> Result<Vec<Option<ObjectInfo>>, CatError> {
        if revs.is_empty() {
            return Ok(Vec::new());
        }
        let mut lines = Vec::new();
        for rev in revs {
            lines.extend_from_slice(&line(rev.as_ref())?);
        }
        self.check_lines(ctx, &lines, revs.len()).await
    }

    /// `rev` and its content.
    pub async fn read(
        &self,
        ctx: &Ctx,
        rev: impl AsRef<[u8]>,
    ) -> Result<(ObjectInfo, Vec<u8>), CatError> {
        let line = line(rev.as_ref())?;
        let info = self.check(ctx, rev.as_ref()).await?;
        if info.size > self.max_blob {
            return Err(CatError::TooLarge(info));
        }
        let mut slot = self.batch.lock().await;
        if ctx.is_cancelled() {
            return Err(CatError::Cancelled);
        }
        let mut live = self.take(&mut slot, BATCH).await?;
        let read = read_object(&mut live.stdout, self.max_blob);
        let result = self.exchange(ctx, &mut live.stdin, &line, read).await;
        match self.settle(ctx, &mut slot, live, result).await? {
            Object::Missing => Err(CatError::Missing),
            // The two processes read apart: a mutable revision can grow between them.
            Object::TooLarge(info) => Err(CatError::TooLarge(info)),
            Object::Found(info, content) => Ok((info, content)),
        }
    }

    /// One run outside the pair; `None` when git exits other than 0.
    async fn one_shot(&self, ctx: &Ctx, args: Vec<OsString>) -> Result<Option<Output>, CatError> {
        let spec = Spec {
            dir: Some(self.dir.clone()),
            args: args.clone(),
            read_only: true,
            ..Spec::default()
        };
        let call = Call::new(ctx.clone());
        let result = self.runner.run(&call, &self.git, spec).await;
        if ctx.is_cancelled() {
            checked(&call, &args, result)?;
            return Err(CatError::Cancelled);
        }
        let output = result?;
        Ok((output.code == 0).then_some(output))
    }

    /// [`Session::check`] for a revision the line protocol cannot frame. Only the id is filled.
    pub async fn check_one_shot(
        &self,
        ctx: &Ctx,
        rev: impl AsRef<[u8]>,
    ) -> Result<ObjectInfo, CatError> {
        let rev = OsString::from_vec(rev.as_ref().to_vec());
        let args = vec!["rev-parse".into(), "--verify".into(), rev];
        let output = self.one_shot(ctx, args).await?.ok_or(CatError::Missing)?;
        Ok(ObjectInfo {
            oid: String::from_utf8_lossy(output.stdout.trim_ascii()).into_owned(),
            kind: String::new(),
            size: 0,
        })
    }

    /// [`Session::read`] for such a revision; the size is asked before the content.
    pub async fn read_one_shot(
        &self,
        ctx: &Ctx,
        rev: impl AsRef<[u8]>,
    ) -> Result<(ObjectInfo, Vec<u8>), CatError> {
        // A mutable revision could resolve differently in each run, so the id is pinned.
        let oid = self.check_one_shot(ctx, rev).await?.oid;
        let args = vec!["cat-file".into(), "-s".into(), OsString::from(&oid)];
        let output = self.one_shot(ctx, args).await?.ok_or(CatError::Missing)?;
        let text = String::from_utf8_lossy(output.stdout.trim_ascii()).into_owned();
        let size: u64 = text.parse().map_err(|error| {
            CatError::Protocol(format!(
                "catfile: cat-file -s {oid}: unparseable size {text:?}: {error}"
            ))
        })?;
        if size > self.max_blob {
            return Err(CatError::TooLarge(ObjectInfo {
                oid: String::new(),
                kind: "blob".to_owned(),
                size,
            }));
        }
        let args = vec!["cat-file".into(), "blob".into(), OsString::from(&oid)];
        let output = self.one_shot(ctx, args).await?.ok_or(CatError::Missing)?;
        let info = ObjectInfo {
            oid: String::new(),
            kind: "blob".to_owned(),
            size: output.stdout.len() as u64,
        };
        Ok((info, output.stdout))
    }

    /// Ends both processes and refuses later requests.
    pub async fn close(&self) {
        self.closed.cancel();
        for slot in [&self.check, &self.batch] {
            if let Some(mut live) = slot.lock().await.live.take() {
                live.process.close().await;
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.closed.cancel();
    }
}

fn line(rev: &[u8]) -> Result<Vec<u8>, CatError> {
    if rev.contains(&b'\n') {
        return Err(CatError::InvalidRev);
    }
    Ok([rev, b"\n"].concat())
}

/// One header line; `None` for `missing` and `ambiguous`, told by the suffix, as the echoed
/// `<rev>:<path>` can hold spaces.
async fn read_header(
    from: &mut (impl AsyncBufRead + Unpin),
) -> Result<Option<ObjectInfo>, CatError> {
    let mut line = Vec::new();
    from.read_until(b'\n', &mut line).await?;
    if line.pop() != Some(b'\n') {
        return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
    }
    if line.ends_with(b" missing") || line.ends_with(b" ambiguous") {
        return Ok(None);
    }
    let line = String::from_utf8_lossy(&line);
    let mut fields = line.splitn(3, ' ');
    let (Some(oid), Some(kind), Some(size)) = (fields.next(), fields.next(), fields.next()) else {
        return Err(CatError::Protocol(format!(
            "catfile: unrecognised batch header {line:?}"
        )));
    };
    let size = size.parse().map_err(|error| {
        CatError::Protocol(format!(
            "catfile: unrecognised size in header {line:?}: {error}"
        ))
    })?;
    Ok(Some(ObjectInfo {
        oid: oid.to_owned(),
        kind: kind.to_owned(),
        size,
    }))
}

/// `size` bytes of content and the newline `--batch` ends them with.
async fn read_content(
    from: &mut (impl AsyncBufRead + Unpin),
    size: u64,
) -> Result<Vec<u8>, CatError> {
    let mut content = vec![0; usize::try_from(size).map_err(io::Error::other)?];
    from.read_exact(&mut content).await?;
    let end = from.read_u8().await?;
    if end != b'\n' {
        return Err(CatError::Protocol(format!(
            "catfile: expected a trailing LF after {size} content bytes, got {end:?}"
        )));
    }
    Ok(content)
}

async fn read_object(from: &mut (impl AsyncBufRead + Unpin), max: u64) -> Result<Object, CatError> {
    let Some(info) = read_header(from).await? else {
        return Ok(Object::Missing);
    };
    if info.size > max {
        // Read and dropped, so the next answer starts right.
        let skip = info.size.saturating_add(1);
        let skipped = tokio::io::copy(&mut from.take(skip), &mut tokio::io::sink()).await?;
        if skipped != skip {
            return Err(io::Error::from(io::ErrorKind::UnexpectedEof).into());
        }
        return Ok(Object::TooLarge(info));
    }
    let content = read_content(from, info.size).await?;
    Ok(Object::Found(info, content))
}

#[cfg(test)]
mod tests {
    use std::pin::Pin;
    use std::task::{Context, Poll};

    use tokio::io::{AsyncRead, ReadBuf};

    use super::*;

    /// Gives at most `step` bytes a read.
    struct Drip {
        data: &'static [u8],
        step: usize,
    }

    impl AsyncRead for Drip {
        fn poll_read(
            mut self: Pin<&mut Self>,
            _: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<io::Result<()>> {
            let take = self.step.min(self.data.len()).min(buf.remaining());
            let (head, rest) = self.data.split_at(take);
            buf.put_slice(head);
            self.data = rest;
            Poll::Ready(Ok(()))
        }
    }

    fn drip(data: &'static [u8], step: usize) -> BufReader<Drip> {
        BufReader::new(Drip { data, step })
    }

    #[tokio::test]
    async fn response_split_across_arbitrary_read_boundaries() {
        let mut from = drip(
            b"0123456789abcdef0123456789abcdef01234567 blob 5\nhello\n",
            3,
        );
        let info = read_header(&mut from)
            .await
            .expect("header")
            .expect("found");
        assert_eq!(info.oid, "0123456789abcdef0123456789abcdef01234567");
        assert_eq!((info.kind.as_str(), info.size), ("blob", 5));
        assert_eq!(read_content(&mut from, 5).await.expect("content"), b"hello");
    }

    #[tokio::test]
    async fn missing_with_spaces_in_the_echoed_input() {
        let mut from = drip(b"HEAD:a file with spaces.txt missing\n", 1);
        assert_eq!(read_header(&mut from).await.expect("header"), None);
    }

    #[tokio::test]
    async fn ambiguous_is_not_found() {
        let mut from = drip(b"76a4f ambiguous\n", 1);
        assert_eq!(read_header(&mut from).await.expect("header"), None);
    }

    #[tokio::test]
    async fn a_malformed_header_errors() {
        let mut from = drip(b"not a real header at all\n", 1);
        assert!(read_header(&mut from).await.is_err());
    }

    #[tokio::test]
    async fn content_without_its_newline_errors() {
        let mut from = drip(b"hello", 5);
        assert!(read_content(&mut from, 5).await.is_err());
    }
}
