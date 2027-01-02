//! A git that says nothing, and one that fails after half a record.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use kira_service::{BoxFuture, testkit};
use kira_svc_gitclient::{End, Output, Reader, RunError};
use tokio::io::{AsyncRead, ReadBuf};

use super::*;

struct Silent;

impl AsyncRead for Silent {
    fn poll_read(
        self: Pin<&mut Self>,
        _: &mut Context<'_>,
        _: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Poll::Pending
    }
}

struct Exit(i32);

impl End for Exit {
    fn wait(&mut self) -> BoxFuture<'_, Result<Output, RunError>> {
        let output = Output {
            code: self.0,
            stderr: "fatal: bad object".into(),
            ..Output::default()
        };
        Box::pin(async { Ok(output) })
    }

    fn close(&mut self) -> BoxFuture<'_, ()> {
        Box::pin(async {})
    }
}

fn scan(stdout: Reader, code: i32, time: Duration) -> Result<Found, GitError> {
    let (_backend, ctx) = testkit::start(Vec::new()).unwrap();
    let call = Call::new(ctx.clone());
    let query = match kira_file_search::compile_commit_query(kira_file_search::CommitQuery {
        text: "x",
        ..Default::default()
    }) {
        kira_file_search::CompiledQuery::Ok(query) => query,
        other => panic!("{other:?}"),
    };
    let work = async move {
        let scan = Scan {
            query: Arc::new(query),
            limit: 10,
            deadline: call.ctx.clock().instant() + time,
            superseded: CancellationToken::new(),
        };
        let process = Process::new(stdout, None, Box::new(Exit(code)));
        scan.run(&call, process, &[OsString::from("log")]).await
    };
    testkit::wait(&ctx, work).unwrap()
}

#[test]
fn the_time_limit_ends_a_read_that_gets_nothing() {
    let found = scan(Box::new(Silent), 0, Duration::from_millis(20)).unwrap();
    assert!(!found.complete && !found.truncated && found.total == 0);
}

#[test]
fn gits_own_failure_outranks_the_record_it_left() {
    let half: &[u8] = b"abc\0def";
    let failed = scan(Box::new(half), 128, Duration::from_secs(5)).unwrap_err();
    assert!(failed.message().contains("bad object"), "{failed:?}");
    let broken = scan(Box::new(half), 0, Duration::from_secs(5)).unwrap_err();
    assert!(broken.message().contains("unterminated"), "{broken:?}");
}
