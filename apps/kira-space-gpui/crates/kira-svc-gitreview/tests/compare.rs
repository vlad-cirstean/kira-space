//! What changed since a person reviewed, over real repositories.

mod repo;

#[cfg(test)]
mod cases {
    use std::collections::HashMap;
    use std::fmt::Write as _;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use kira_svc_gitreview::{CommentKind, ContentKind, DiffMode, Draft, ReviewState};
    use kira_wire::gitreview::CommentAnchor;
    use kira_wire::gitsession::{CommentEntry, ReviewFileDiffResult, ReviewFileStatus};
    use kira_wire::porcelain::FileDiffBodyKind;

    use super::repo::{Repo, lr, run};

    const THREE: &str = "line1\nline2\nline3\n";
    const BASE: &str = "a\nb\nc\nd\ne\n";

    /// A repository whose one commit has `a.txt`.
    async fn with_file(ctx: kira_service::Ctx, content: &str) -> (Repo, String) {
        let repo = Repo::new(ctx).await;
        repo.write("a.txt", content);
        let sha = repo.commit().await;
        (repo, sha)
    }

    async fn diff(repo: &mut Repo, base: &str, branch: &str, path: &str) -> ReviewFileDiffResult {
        let review = repo.review().await;
        let found = review
            .file_diff(&repo.call, base, branch, path, DiffMode::SinceReview)
            .await;
        found.unwrap().0
    }

    async fn mark(repo: &mut Repo, path: &str) {
        let review = repo.review().await;
        review
            .mark(&repo.call, "main", path, true, None)
            .await
            .unwrap();
    }

    async fn comment_on_line_two(repo: &mut Repo, branch: &str, at: &str) -> CommentEntry {
        let review = repo.review().await;
        let added = review
            .add_comment(
                &repo.call,
                branch,
                at,
                Draft {
                    path: "a.txt",
                    range: lr(2, 2),
                    body: "note",
                    kind: CommentKind::Change,
                },
            )
            .await;
        added.unwrap()
    }

    async fn only_comment(repo: &mut Repo, at: Option<&str>) -> (String, CommentEntry) {
        let review = repo.review().await;
        let mut listed = review.comments(&repo.call, "main", at).await.unwrap();
        assert_eq!(listed.comments.len(), 1);
        (listed.at, listed.comments.remove(0))
    }

    /// A repository holding `a.txt` with a comment on its second line.
    async fn commented(ctx: kira_service::Ctx) -> (Repo, String, CommentEntry) {
        let (mut repo, sha) = with_file(ctx, THREE).await;
        let added = comment_on_line_two(&mut repo, "main", &sha).await;
        (repo, sha, added)
    }

    /// [`commented`], then the commit amended with another third line.
    async fn amended(ctx: kira_service::Ctx) -> (Repo, String) {
        let (repo, sha, _) = commented(ctx).await;
        repo.write("a.txt", "line1\nline2\nline3-changed\n");
        repo.amend().await;
        (repo, sha)
    }

    /// A repository holding `a.txt`, marked reviewed.
    async fn marked(ctx: kira_service::Ctx) -> (Repo, String) {
        let (mut repo, sha) = with_file(ctx, THREE).await;
        mark(&mut repo, "a.txt").await;
        (repo, sha)
    }

    #[test]
    fn a_comment_stays_exact_after_unrelated_commits() {
        run(async |ctx| {
            let (mut repo, _, added) = commented(ctx).await;
            repo.write("b.txt", "unrelated\n");
            repo.commit().await;

            let (_, got) = only_comment(&mut repo, None).await;
            assert_eq!(got.id, added.id);
            assert_eq!(got.anchor, CommentAnchor::EXACT);
            assert_eq!(got.range, lr(2, 2));
        });
    }

    #[test]
    fn a_comment_is_projected_when_lines_shift_above() {
        run(async |ctx| {
            let (mut repo, _, _) = commented(ctx).await;
            repo.write("a.txt", format!("x1\nx2\nx3\nx4\nx5\n{THREE}"));
            repo.commit().await;

            let (_, got) = only_comment(&mut repo, None).await;
            assert_eq!(got.anchor, CommentAnchor::PROJECTED);
            assert_eq!(got.range, lr(7, 7));
        });
    }

    #[test]
    fn a_comment_is_removed_when_its_lines_are_deleted() {
        run(async |ctx| {
            let (mut repo, _, _) = commented(ctx).await;
            repo.write("a.txt", "line1\nline3\n");
            repo.commit().await;

            let (_, got) = only_comment(&mut repo, None).await;
            assert_eq!(got.anchor, CommentAnchor::REMOVED);
            assert_eq!(got.range, lr(2, 2));
        });
    }

    #[test]
    fn a_comment_is_stale_after_an_amend() {
        run(async |ctx| {
            let (mut repo, sha) = amended(ctx).await;

            let (_, got) = only_comment(&mut repo, None).await;
            assert_eq!(got.anchor, CommentAnchor::STALE);
            assert_eq!(got.range, lr(2, 2));
            assert_eq!(got.anchor_sha, sha);
        });
    }

    #[test]
    fn a_comment_is_stale_after_a_prune() {
        run(async |ctx| {
            let (mut repo, _) = amended(ctx).await;
            repo.prune().await;

            let (_, got) = only_comment(&mut repo, None).await;
            assert_eq!(got.anchor, CommentAnchor::STALE);
        });
    }

    #[test]
    fn a_comment_is_exact_at_an_older_revision_asked_for() {
        run(async |ctx| {
            let (mut repo, sha, _) = commented(ctx).await;
            repo.write("a.txt", "line1\nline2-changed\nline3\n");
            repo.commit().await;

            let (at, got) = only_comment(&mut repo, Some(&sha)).await;
            assert_eq!(at, sha);
            assert_eq!(got.anchor, CommentAnchor::EXACT);
            assert_eq!(got.range, lr(2, 2));
        });
    }

    /// A reply is stored before its anchoring: a failure there must not report it as failed.
    #[test]
    fn a_reply_succeeds_when_the_branch_is_gone() {
        run(async |ctx| {
            let (mut repo, sha) = with_file(ctx, THREE).await;
            let added = comment_on_line_two(&mut repo, "gone", &sha).await;
            let review = repo.review().await;
            let got = review
                .reply(&repo.call, "gone", &added.id, "reply")
                .await
                .unwrap();
            assert_eq!(got.anchor, CommentAnchor::STALE);
            assert_eq!(got.replies.len(), 1);
        });
    }

    #[test]
    fn a_file_is_unchanged_after_unrelated_commits() {
        run(async |ctx| {
            let (mut repo, _) = marked(ctx).await;
            repo.write("b.txt", "unrelated\n");
            repo.commit().await;

            let got = diff(&mut repo, "main", "main", "a.txt").await;
            assert_eq!(got.delta_source, "unchanged");
            assert_eq!(got.line_count, 3);
        });
    }

    /// Commits the edit and reads the diff of `a.txt`, which the fast tier must answer.
    async fn committed_fast(repo: &mut Repo) -> ReviewFileDiffResult {
        repo.commit().await;
        let got = diff(repo, "main", "main", "a.txt").await;
        assert_eq!(got.delta_source, "fast");
        got
    }

    #[test]
    fn an_ordinary_edit_takes_the_fast_tier() {
        run(async |ctx| {
            let (mut repo, sha) = marked(ctx).await;
            repo.write("a.txt", format!("{THREE}line4\n"));
            let got = committed_fast(&mut repo).await;
            assert_eq!(got.body.kind, FileDiffBodyKind::TEXT);
            assert!(!got.body.hunks.is_empty());
            assert_eq!(got.line_count, 4);
            assert_eq!(got.reviewed_ranges, [lr(1, 3)]);
            assert_eq!(got.reviewed_at_sha, Some(sha));
        });
    }

    /// A patch too large to parse has no hunks; the line count must still be the real one.
    #[test]
    fn a_fast_patch_over_the_limit_still_reports_the_line_count() {
        run(async |ctx| {
            let (mut repo, _) = marked(ctx).await;
            let mut big = String::new();
            for at in 0..15_000 {
                writeln!(
                    big,
                    "a wholly different line number {at} with enough padding to push the raw diff \
                     well past the one mebibyte cap on a patch, whatever git's headers add"
                )
                .unwrap();
            }
            repo.write("a.txt", big);
            let got = committed_fast(&mut repo).await;
            assert_eq!(got.body.kind, FileDiffBodyKind::TOO_LARGE);
            assert_eq!(got.line_count, 15_000);
        });
    }

    async fn rewritten(ctx: kira_service::Ctx, prune: bool) -> ReviewFileDiffResult {
        let (mut repo, sha) = marked(ctx).await;
        repo.write("a.txt", format!("{THREE}line4\n"));
        repo.amend().await;
        if prune {
            repo.prune().await;
        }
        let got = diff(&mut repo, "main", "main", "a.txt").await;
        assert_eq!(got.reviewed_at_sha, Some(sha));
        got
    }

    #[test]
    fn a_rewritten_commit_takes_the_slow_tier() {
        run(async |ctx| {
            let got = rewritten(ctx, false).await;
            assert_eq!(got.delta_source, "slow");
            assert_eq!(got.body.kind, FileDiffBodyKind::TEXT);
            assert_eq!(got.line_count, 4);
            assert_eq!(got.reviewed_ranges, [lr(1, 3)]);
        });
    }

    #[test]
    fn a_pruned_commit_takes_the_slow_tier() {
        run(async |ctx| {
            let got = rewritten(ctx, true).await;
            assert_eq!(got.delta_source, "slow");
            assert_eq!(got.body.kind, FileDiffBodyKind::TEXT);
            assert!(!got.body.hunks.is_empty());
        });
    }

    #[test]
    fn a_rewritten_binary_has_no_snapshot_to_compare() {
        run(async |ctx| {
            let mut repo = Repo::new(ctx).await;
            repo.write("img.bin", [0x89, b'P', 0, 1, 2]);
            repo.commit().await;
            mark(&mut repo, "img.bin").await;
            repo.write("img.bin", [0x89, b'P', 0, 0xff, 0xfe]);
            repo.amend().await;

            let got = diff(&mut repo, "main", "main", "img.bin").await;
            assert_eq!(got.delta_source, "snapshotUnavailable");
        });
    }

    async fn on_a_feature_branch(ctx: kira_service::Ctx) -> Repo {
        let (repo, _) = with_file(ctx, "line1\n").await;
        repo.git(&["checkout", "-q", "-b", "feature"]).await;
        repo.write("a.txt", "line1\nline2\n");
        repo.commit().await;
        repo
    }

    #[test]
    fn a_file_without_a_record_shows_the_whole_range() {
        run(async |ctx| {
            let mut repo = on_a_feature_branch(ctx).await;
            let got = diff(&mut repo, "main", "feature", "a.txt").await;
            assert_eq!(got.delta_source, "noSnapshot");
            assert!(got.reviewed_ranges.is_empty());
            assert_eq!(got.reviewed_at_sha, None);
            assert_eq!(got.body.kind, FileDiffBodyKind::TEXT);
            assert!(!got.body.hunks.is_empty());
            assert_eq!(got.line_count, 2);
        });
    }

    #[test]
    fn the_merge_base_is_asked_once_until_the_refs_move() {
        run(async |ctx| {
            let mut repo = on_a_feature_branch(ctx).await;
            let review = repo.review().await;
            let first = review.files(&repo.call, "main", "feature").await.unwrap();
            review.files(&repo.call, "main", "feature").await.unwrap();
            assert_eq!(repo.merge_bases.load(Ordering::SeqCst), 1);

            repo.write("a.txt", "line1\nline2\nline3\n");
            repo.commit().await;
            let review = repo.review().await;
            let next = review.files(&repo.call, "main", "feature").await.unwrap();
            assert_eq!(repo.merge_bases.load(Ordering::SeqCst), 2);
            assert_eq!(next.merge_base, first.merge_base);
        });
    }

    #[test]
    fn a_mark_stores_the_blob_git_names() {
        run(async |ctx| {
            let (mut repo, sha) = with_file(ctx, THREE).await;
            let review = repo.review().await;
            let record = review
                .mark(&repo.call, "main", "a.txt", true, None)
                .await
                .unwrap();
            assert_eq!(record.blob_oid, repo.blob(&sha, "a.txt").await);
            assert_eq!(record.state, ReviewState::Full);
        });
    }

    #[test]
    fn a_rename_without_an_edit_keeps_its_review() {
        run(async |ctx| {
            let mut repo = Repo::new(ctx).await;
            repo.write("keep.txt", "one\ntwo\nthree\nfour\nfive\n");
            repo.write("edit.txt", "alpha\nbeta\ngamma\ndelta\nepsilon\n");
            repo.commit().await;
            repo.git(&["checkout", "-q", "-b", "feature"]).await;
            repo.write("other.txt", "x\n");
            repo.commit().await;
            let review = repo.review().await;
            let paths = vec!["keep.txt".to_owned(), "edit.txt".to_owned()];
            let marked = review
                .mark_many(&repo.call, "feature", paths, true)
                .await
                .unwrap();
            assert_eq!(marked.len(), 2);
            repo.git(&["mv", "keep.txt", "kept.txt"]).await;
            repo.git(&["mv", "edit.txt", "edited.txt"]).await;
            repo.write("edited.txt", "alpha\nbeta\ngamma\ndelta\nepsilon\nzeta\n");
            repo.commit().await;

            let review = repo.review().await;
            let listed = review.files(&repo.call, "main", "feature").await.unwrap();
            let got: HashMap<String, ReviewFileStatus> = listed
                .files
                .into_iter()
                .map(|file| (file.change.path, file.review))
                .collect();
            assert_eq!(got["kept.txt"].kind, "full");
            assert!(!got["kept.txt"].changed_since_review);
            assert_eq!(got["edited.txt"].kind, "none");
        });
    }

    /// A file marked over the snapshot limit stores no line count; once it shrinks the delta
    /// measures the real one.
    #[test]
    fn a_ranged_mark_works_after_a_too_large_file_shrinks() {
        run(async |ctx| {
            let (mut repo, _) = with_file(ctx, THREE).await;
            let lines = |count: usize| {
                let mut out = String::new();
                for at in 0..count {
                    writeln!(out, "line {at:06} padded {}", "x".repeat(80)).unwrap();
                }
                out
            };
            repo.write("a.txt", lines(12_000));
            repo.commit().await;
            let review = repo.review().await;
            let record = review
                .mark(&repo.call, "main", "a.txt", true, None)
                .await
                .unwrap();
            assert_eq!(record.content_kind, ContentKind::TooLarge);
            let refused = review
                .mark(&repo.call, "main", "a.txt", true, Some(vec![lr(1, 2)]))
                .await;
            assert!(refused.is_err(), "a ranged mark needs text");

            repo.write("a.txt", lines(8_000));
            repo.commit().await;
            let review = repo.review().await;
            let record = review
                .mark(&repo.call, "main", "a.txt", true, Some(vec![lr(1, 10)]))
                .await
                .unwrap();
            assert_eq!(record.line_count, 8_000);
            assert_eq!(record.state, ReviewState::Partial);
            assert_eq!(record.ranges, [lr(1, 10)]);
        });
    }

    #[test]
    fn uncommitted_marks_move_with_the_lines() {
        run(async |ctx| {
            let (mut repo, _) = with_file(ctx, BASE).await;
            repo.write("a.txt", "a\nb\nC!\nd\ne\n");
            let working = repo.working().await;
            let paths = ["a.txt".to_owned()];
            working
                .mark(
                    &repo.call,
                    &paths,
                    true,
                    Some(vec![lr(3, 3)]),
                    &Default::default(),
                )
                .await
                .unwrap();
            let seen = |content: &str| {
                repo.write("a.txt", content);
                working.file(&repo.call, "a.txt")
            };
            assert_eq!(
                seen("a\nb\nC!\nd\ne\n").await.unwrap().reviewed_ranges,
                [lr(3, 3)]
            );
            assert_eq!(
                seen("top\na\nb\nC!\nd\ne\n").await.unwrap().reviewed_ranges,
                [lr(4, 4)]
            );
            let edited = seen("a\nb\nC!!\nd\ne\n").await.unwrap();
            assert!(
                edited.reviewed_ranges.is_empty(),
                "an edit reopens the line"
            );
        });
    }

    #[test]
    fn a_commit_of_the_whole_work_moves_the_marks_and_drops_the_record() {
        run(async |ctx| {
            let (mut repo, base) = with_file(ctx, BASE).await;
            let work = "a\nb\nC!\nd\ne\n";
            repo.write("a.txt", work);
            let working = repo.working().await;
            let paths = ["a.txt".to_owned()];
            working
                .mark(&repo.call, &paths, true, None, &Default::default())
                .await
                .unwrap();
            assert!(working.promote(&repo.call).await.unwrap().is_empty());
            repo.commit().await;

            let working = repo.working().await;
            assert_eq!(working.promote(&repo.call).await.unwrap(), ["a.txt"]);
            let got = diff(&mut repo, &base, "main", "a.txt").await;
            assert_eq!(got.reviewed_ranges, [lr(3, 3)], "only the changed line");
            let states = working.states(&repo.call, &paths).await.unwrap();
            assert_eq!(states.reviews["a.txt"].kind, "none");

            // An unmark in the committed view must not come back with the next promotion.
            let review = repo.review().await;
            review
                .mark(&repo.call, "main", "a.txt", false, Some(vec![lr(3, 3)]))
                .await
                .unwrap();
            assert!(working.promote(&repo.call).await.unwrap().is_empty());
            let got = diff(&mut repo, &base, "main", "a.txt").await;
            assert!(got.reviewed_ranges.is_empty());
        });
    }

    #[test]
    fn a_partial_commit_keeps_the_uncommitted_ranges() {
        run(async |ctx| {
            let (mut repo, base) = with_file(ctx, BASE).await;
            let both = "A!\nb\nc\nd\nE!\n";
            repo.write("a.txt", both);
            let working = repo.working().await;
            let paths = ["a.txt".to_owned()];
            working
                .mark(
                    &repo.call,
                    &paths,
                    true,
                    Some(vec![lr(1, 1), lr(5, 5)]),
                    &Default::default(),
                )
                .await
                .unwrap();
            repo.write("a.txt", "A!\nb\nc\nd\ne\n");
            repo.commit().await;
            repo.write("a.txt", both);

            let working = repo.working().await;
            assert_eq!(working.promote(&repo.call).await.unwrap(), ["a.txt"]);
            let left = working.file(&repo.call, "a.txt").await.unwrap();
            assert_eq!(left.reviewed_ranges, [lr(5, 5)]);
            let got = diff(&mut repo, &base, "main", "a.txt").await;
            assert_eq!(got.reviewed_ranges, [lr(1, 1)]);
        });
    }

    #[test]
    fn a_commit_moves_the_comments_it_contains() {
        run(async |ctx| {
            let (mut repo, _) = with_file(ctx, BASE).await;
            let work = "a\nb\nC!\nd\nE!\n";
            repo.write("a.txt", work);
            let working = repo.working().await;
            let add = |line, body, kind| {
                let draft = Draft {
                    path: "a.txt",
                    range: lr(line, line),
                    body,
                    kind,
                };
                working.add_comment(&repo.call, draft, "")
            };
            let landed = add(3, "why", CommentKind::Change).await.unwrap();
            let open = add(5, "and this", CommentKind::Question).await.unwrap();
            repo.write("a.txt", "a\nb\nC!\nd\ne\n");
            repo.commit().await;
            repo.write("a.txt", work);
            let working = repo.working().await;
            working.promote(&repo.call).await.unwrap();

            let review = repo.review().await;
            let listed = review.comments(&repo.call, "main", None).await.unwrap();
            let got: HashMap<String, CommentEntry> = listed
                .comments
                .into_iter()
                .map(|comment| (comment.id.clone(), comment))
                .collect();
            let one = &got[&landed.id];
            assert_eq!(
                (one.origin.as_str(), &one.anchor),
                ("commit", &CommentAnchor::EXACT)
            );
            assert_eq!(one.range, lr(3, 3));
            let other = &got[&open.id];
            assert_eq!(
                (other.origin.as_str(), &other.anchor),
                ("working", &CommentAnchor::UNCOMMITTED)
            );
            assert_eq!(other.range, lr(5, 5));
            let uncommitted = working.comments(&repo.call).await.unwrap();
            assert_eq!(uncommitted.len(), 1);
            assert_eq!(uncommitted[0].id, open.id);
            assert_eq!(uncommitted[0].anchor, CommentAnchor::EXACT);
        });
    }

    /// The count of a ready range is kept for the graph, and dropped with its refs.
    #[test]
    fn the_range_count_goes_with_the_refs() {
        run(async |ctx| {
            let mut repo = on_a_feature_branch(ctx).await;
            let review = repo.review().await;
            let found = review
                .resolve_base(&repo.call, "feature", None)
                .await
                .unwrap();
            assert_eq!(found.base.as_deref(), Some("main"));
            assert_eq!(found.range.kind, "ready");
            assert_eq!(found.range.commit_count, Some(1));
            assert_eq!(review.take_range_count("main", "feature"), Some(1));
            assert_eq!(review.take_range_count("main", "main"), None);

            repo.write("a.txt", "line1\nline2\nline3\n");
            repo.commit().await;
            let review = repo.review().await;
            assert_eq!(review.take_range_count("main", "feature"), None);
        });
    }

    /// A mark whose caller leaves leaves the record and its captured block, both or neither.
    #[test]
    fn a_dropped_mark_keeps_record_and_captured_block_together() {
        run(async |ctx| {
            let (mut repo, _) = marked(ctx).await;
            let first = repo.head().await;
            repo.write("a.txt", "line1\nline3\n");
            let second = repo.commit().await;
            let review = repo.review().await;

            let id = repo.entry().await.repo.identity.summary.repo_id.clone();
            for waited in 0..200 {
                let call = repo.call.clone();
                let mark = review.mark(&call, "main", "a.txt", true, None);
                let wait = Duration::from_millis(waited * 2);
                let finished = tokio::time::timeout(wait, mark).await.is_ok();
                if !finished {
                    // Time for whatever the dropped call started to end.
                    tokio::time::sleep(Duration::from_millis(500)).await;
                }
                let store = repo.reviews.store();
                let found = store.record(&repo.call.ctx, &id, "main", "a.txt").await;
                let sha = found.unwrap().unwrap().0.reviewed_at_sha;
                let removed = store.removed(&repo.call.ctx, &id, "main").await.unwrap();
                if sha == first {
                    assert!(removed.is_empty(), "a block without its record");
                    continue;
                }
                assert_eq!(sha, second);
                assert_eq!(removed.len(), 1, "the block went in before the record");
                return;
            }
            panic!("no run finished");
        });
    }

    #[test]
    fn a_fresh_file_is_not_a_database() {
        run(async |ctx| {
            let (mut repo, _) = with_file(ctx, THREE).await;
            std::fs::write(
                repo.db(),
                b"not a database, and long enough to be read as one",
            )
            .unwrap();
            let review = repo.review().await;
            assert!(review.files(&repo.call, "main", "main").await.is_err());
            std::fs::remove_file(repo.db()).unwrap();
            assert!(review.files(&repo.call, "main", "main").await.is_ok());
        });
    }
}
