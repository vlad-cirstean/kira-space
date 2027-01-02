//! History search over real repositories.

use std::sync::Arc;
use std::time::Duration;

use futures_util::FutureExt;
use kira_file_search::{CommitQuery, Compiled, CompiledQuery, compile_commit_query};
use kira_git_porcelain::log::{Scope, WalkSpec};
use kira_svc_gitsession::{Conn, Limits, Walk};
use kira_svc_oplog::Origin;
use tokio::task::unconstrained;
use tokio::time::timeout;

use crate::fixture::{Fixture, SOON, run};

const LINGER: Duration = Duration::from_secs(60);

fn query(text: &str) -> Compiled {
    let query = CommitQuery {
        text,
        ..CommitQuery::default()
    };
    match compile_commit_query(query) {
        CompiledQuery::Ok(compiled) => compiled,
        other => panic!("{other:?}"),
    }
}

async fn open(fixture: &Fixture, spec: WalkSpec) -> (Arc<Conn>, Arc<Walk>) {
    let conn = Conn::new(Origin::default(), true, Arc::new(|_| {}), None);
    let git = std::path::Path::new("git");
    let repo = conn
        .open(&fixture.registry, &fixture.call, git, &fixture.path(""))
        .await
        .unwrap()
        .repo_id;
    let walk = conn.walk(&repo, spec, 2, None).await.unwrap();
    (conn, walk)
}

#[test]
fn a_search_reaches_past_what_is_loaded_and_caps_hits_but_not_the_total() {
    run(LINGER, async |fixture: Fixture| {
        fixture
            .git(&[
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "routine",
                "-m",
                "Renames the Zebra module.",
            ])
            .await;
        for n in 0..4 {
            fixture.commit_file("f", &n.to_string()).await;
        }
        let (conn, walk) = open(&fixture, WalkSpec::default()).await;
        let call = &fixture.call;

        let found = walk
            .search(call, &query("zebra"), Limits::of(None))
            .await
            .unwrap();
        assert_eq!((found.total, found.scanned, found.complete), (1, 6, true));
        assert_eq!(found.hits[0].fields, ["body"]);
        assert_eq!(found.hits[0].subject, "routine");
        assert_eq!(walk.status(call).await.unwrap().loaded, 0);

        let capped = walk
            .search(call, &query("t@example"), Limits::of(Some(2)))
            .await
            .unwrap();
        assert_eq!((capped.hits.len(), capped.total), (2, 6));
        assert!(capped.truncated && capped.complete);

        let spent = Limits {
            hits: 200,
            time: Duration::ZERO,
        };
        let cut = walk.search(call, &query("zebra"), spent).await.unwrap();
        assert!(!cut.complete);

        let (ctx, stop) = call.ctx.cancellable();
        stop.cancel();
        let gone = kira_svc_gitclient::Call {
            ctx,
            ..call.clone()
        };
        let error = walk.search(&gone, &query("zebra"), Limits::of(None)).await;
        assert_eq!(error.unwrap_err().code(), "E_GIT_CANCELLED");
        conn.close().await;
    });
}

#[test]
fn a_search_reads_the_walks_own_revisions() {
    run(LINGER, async |fixture: Fixture| {
        fixture.git(&["checkout", "-q", "-b", "side"]).await;
        fixture
            .git(&["commit", "-q", "--allow-empty", "-m", "aside"])
            .await;
        fixture.git(&["checkout", "-q", "main"]).await;
        let head = WalkSpec {
            scope: Scope::Head,
            ..WalkSpec::default()
        };
        let (conn, walk) = open(&fixture, head).await;
        let found = walk
            .search(&fixture.call, &query("aside"), Limits::of(None))
            .await
            .unwrap();
        assert_eq!((found.total, found.scanned), (0, 1));
        conn.close().await;
    });
}

/// The write gate holds a search before its scan, so each way of ending it is certain to find it
/// running. A search is polled here up to that wait: a spawned one may start after a later one, and
/// then supersedes it and waits at the gate for good.
#[test]
fn a_newer_search_and_a_reset_cancel_the_running_one() {
    run(LINGER, async |fixture: Fixture| {
        let (conn, walk) = open(&fixture, WalkSpec::default()).await;
        let call = fixture.call.clone();
        let hold = fixture.hold().await;
        let one = query("one");
        // Unconstrained, so that only the gate can leave the one poll pending.
        let search = || Box::pin(unconstrained(walk.search(&call, &one, Limits::of(None))));

        let write = hold.repo.write(&call.ctx).await.unwrap();
        let mut first = search();
        assert!((&mut first).now_or_never().is_none());
        let mut second = search();
        assert!((&mut second).now_or_never().is_none());
        let error = timeout(SOON, first).await.unwrap().unwrap_err();
        assert_eq!(error.code(), "E_GIT_CANCELLED");
        drop(write);
        assert_eq!(second.await.unwrap().total, 1);

        let write = hold.repo.write(&call.ctx).await.unwrap();
        let mut running = search();
        assert!((&mut running).now_or_never().is_none());
        walk.mark_stale();
        let status = {
            let (walk, call) = (walk.clone(), call.clone());
            tokio::spawn(async move { walk.status(&call).await })
        };
        let error = timeout(SOON, running).await.unwrap().unwrap_err();
        assert_eq!(error.code(), "E_GIT_CANCELLED");
        drop(write);
        status.await.unwrap().unwrap();

        drop(hold);
        conn.close().await;
    });
}
