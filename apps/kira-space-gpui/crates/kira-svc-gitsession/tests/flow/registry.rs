use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use kira_svc_gitsession::ChangeKind;
use tokio::sync::mpsc;

use crate::fixture::{Fixture, SOON, eventually, run};

#[test]
fn holds_share_an_entry_that_lingers_and_then_ends() {
    run(Duration::from_millis(200), async |fixture: Fixture| {
        let first = fixture.hold().await;
        let second = fixture.hold().await;
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(fixture.registry.held(), 1);
        assert_eq!(fixture.counting.attached.load(Ordering::SeqCst), 1);
        let repo_id = first.repo.identity.summary.repo_id.clone();
        let entry = Arc::clone(&first);
        drop(first);
        assert!(fixture.registry.is_open(&repo_id));
        drop(second);
        assert!(!fixture.registry.is_open(&repo_id));

        // A hold taken while it lingers reuses it, and the old timer does nothing.
        let again = fixture.hold().await;
        assert!(Arc::ptr_eq(&entry, &again));
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert!(!entry.is_torn_down());
        drop(again);

        eventually("the entry ends", || entry.is_torn_down()).await;
        let stopped = fixture.counting.stopped.clone();
        eventually("the extension stops", || {
            stopped.load(Ordering::SeqCst) == 1
        })
        .await;
        assert!(entry.cat_file().is_err());
        let after = fixture.hold().await;
        assert!(!Arc::ptr_eq(&entry, &after));
    });
}

#[test]
fn subscribers_hear_of_changes_and_the_head_follows() {
    run(Duration::from_secs(60), async |fixture: Fixture| {
        let hold = fixture.hold().await;
        let (to, mut from) = mpsc::unbounded_channel();
        let subscription = hold.subscribe(move |kind| {
            to.send(kind).ok();
        });
        let generation = hold.generation();
        fixture.git(&["switch", "-q", "-c", "topic"]).await;
        let heard = tokio::time::timeout(SOON, async {
            while from
                .recv()
                .await
                .is_some_and(|kind| kind != ChangeKind::Refs)
            {}
        });
        assert!(heard.await.is_ok(), "no refs change");
        assert!(hold.generation() > generation);
        assert_eq!(hold.head(&fixture.call).await.unwrap().name, "topic");

        hold.signal_change_requests();
        let heard = tokio::time::timeout(SOON, async {
            while from
                .recv()
                .await
                .is_some_and(|kind| kind != ChangeKind::ChangeRequests)
            {}
        });
        assert!(heard.await.is_ok(), "no change request signal");
        drop(subscription);
    });
}

#[test]
fn close_ends_every_entry_and_refuses_later_holds() {
    run(Duration::from_secs(60), async |fixture: Fixture| {
        let hold = fixture.hold().await;
        let cat_file = hold.cat_file().unwrap();
        assert!(cat_file.check(&fixture.call.ctx, "HEAD").await.is_ok());
        fixture.registry.close().await;
        assert!(hold.is_torn_down());
        assert_eq!(fixture.counting.stopped.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.counting.closed.load(Ordering::SeqCst), 1);
        assert_eq!(fixture.registry.held(), 0);
        let refused = fixture
            .registry
            .acquire(&fixture.call, Path::new("git"), &fixture.path(""), false)
            .await;
        assert_eq!(refused.err().map(|error| error.code()), Some("E_CONFLICT"));
    });
}
