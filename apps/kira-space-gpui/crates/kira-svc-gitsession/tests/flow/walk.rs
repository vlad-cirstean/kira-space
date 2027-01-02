use std::sync::{Arc, Mutex};
use std::time::Duration;

use kira_git_porcelain::log::WalkSpec;
use kira_svc_gitsession::{ChangeKind, Conn, ConnEvent};
use kira_svc_oplog::Origin;

use crate::fixture::{Fixture, eventually, run};

const LINGER: Duration = Duration::from_secs(60);

#[test]
fn a_window_walks_replays_and_starts_again_after_a_ref_change() {
    run(LINGER, async |fixture: Fixture| {
        for n in 0..4 {
            fixture.commit_file("f", &n.to_string()).await;
        }
        let heard = Arc::new(Mutex::new(Vec::new()));
        let events = heard.clone();
        let emit = Arc::new(move |event| events.lock().unwrap().push(event));
        let conn = Conn::new(Origin::default(), true, emit, None);
        let (call, path) = (&fixture.call, fixture.path(""));
        let git = std::path::Path::new("git");
        let repo = conn
            .open(&fixture.registry, call, git, &path)
            .await
            .unwrap()
            .repo_id;
        conn.open(&fixture.registry, call, git, &path)
            .await
            .unwrap();
        assert_eq!(fixture.registry.held(), 1);

        let walk = conn
            .walk(&repo, WalkSpec::default(), 2, None)
            .await
            .unwrap();
        let (take, mut taken) = tokio::sync::mpsc::channel(16);
        walk.stream(call, None, &take).await.unwrap();
        assert!(walk.load_more(call, 1).await.unwrap());
        walk.stream(call, Some(2), &take).await.unwrap();
        let status = walk.status(call).await.unwrap();
        assert_eq!((status.loaded, status.remaining), (4, 1));

        // The next stream reads back as many rows as the reset dropped.
        fixture.commit_file("f", "new").await;
        let changed = ConnEvent::RepoChanged {
            repo_id: repo.clone(),
            kind: ChangeKind::Refs,
        };
        eventually("the change is heard", || {
            heard.lock().unwrap().contains(&changed)
        })
        .await;
        walk.stream(call, Some(4), &take).await.unwrap();
        let mut chunks = Vec::new();
        while let Ok(chunk) = taken.try_recv() {
            chunks.push((chunk.from, chunk.to, chunk.source, chunk.exhausted));
        }
        assert_eq!(
            chunks,
            [
                (0, 2, "git", false),
                (2, 4, "cache", false),
                (0, 4, "git", false),
            ]
        );

        conn.close().await;
        assert!(walk.status(call).await.is_err());
        assert!(conn.entry(&repo).is_err());
    });
}
