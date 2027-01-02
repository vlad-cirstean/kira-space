use std::time::Duration;

use kira_wire::porcelain::{FileChangeKind, FileDiffBodyKind};

use crate::fixture::{Fixture, run};

const LINGER: Duration = Duration::from_secs(60);

#[test]
fn a_commit_its_diff_its_blob_and_the_branch_facts_are_read() {
    run(LINGER, async |fixture: Fixture| {
        fixture.commit_file("f", "one\n").await;
        fixture.git(&["switch", "-q", "-c", "side"]).await;
        fixture.commit_file("f", "one\ntwo\n").await;
        let entry = fixture.hold().await;
        let call = &fixture.call;

        let (_, side) = entry.worktree_head(call, &fixture.path("")).await.unwrap();
        let detail = entry.commit_detail(call, &side, 0).await.unwrap();
        assert_eq!(detail.files[0].path, "f");
        assert!(entry.commit_detail(call, &side, 1).await.is_err());
        let (diff, bytes) = entry.file_diff(call, &side, "f", None, 0).await.unwrap();
        assert_eq!(diff.body.kind, FileDiffBodyKind::TEXT);
        assert!(bytes > 0);

        assert_eq!(entry.blob(call, &side, "f").await.unwrap().kind, "found");
        assert_eq!(entry.blob(call, &side, "no").await.unwrap().kind, "missing");
        assert!(entry.go_to_target(call, &side, "../out").await.is_err());
        let live = entry.go_to_target(call, &side, "f").await.unwrap();
        assert_eq!(live.kind, "live");
        let blame = entry.blame_line(call, None, "f", 2).await.unwrap();
        assert_eq!(blame.sha, side);

        fixture.write("new", "x");
        let changes = entry.working_detail(call).await.unwrap();
        assert_eq!(changes[0].kind, FileChangeKind::ADDED);

        assert_eq!(entry.count_range(call, "main", "side").await.unwrap(), 1);
        assert_eq!(
            entry.ahead_behind(call, "side", "main").await.unwrap(),
            (1, 0)
        );
        let main = entry.main_ref(call).await.unwrap().unwrap();
        assert_eq!(main.0, "refs/heads/main");
        let base = entry.merge_base(call, "main", "side").await.unwrap();
        assert_eq!(base.as_deref(), Some(main.1.as_str()));
        let (lines, paths) = (entry.range_changes(call, "main", "side"), ["f".to_owned()]);
        assert_eq!(lines.await.unwrap()[0].added, 1);
        let oids = entry.blob_oids(call, "side", &paths).await.unwrap();
        assert!(oids[0].is_some());
        let patch = entry.diff_patch_id(call, "main", "side").await.unwrap();
        assert_eq!(
            entry.recent_patch_ids(call, "side", 1).await.unwrap(),
            [patch.unwrap()]
        );
        assert_eq!(entry.branch_inventory(call).await.unwrap().len(), 2);
        assert!(!entry.check_branch_name(call, "a..b").await.unwrap());
    });
}
