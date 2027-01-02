//! A review from the first mark to the sweep, over one real repository.

#[cfg(test)]
mod repo;

#[cfg(test)]
mod cases {
    use std::collections::BTreeMap;
    use std::sync::atomic::Ordering;

    use kira_svc_gitreview::{CommentKind, DiffMode, Draft, IDLE_TTL};
    use kira_wire::gitreview::CommentAnchor;
    use kira_wire::gitsession::ReviewFileStatus;

    use super::repo::{Repo, lr, run};

    /// The status of `a.txt` in the range over `base`.
    async fn status(repo: &mut Repo) -> ReviewFileStatus {
        let review = repo.review().await;
        let files = review
            .files(&repo.call, "base", "main")
            .await
            .unwrap()
            .files;
        let found = files.into_iter().find(|file| file.change.path == "a.txt");
        found.unwrap().review
    }

    async fn source(repo: &mut Repo) -> String {
        let review = repo.review().await;
        let found = review
            .file_diff(&repo.call, "base", "main", "a.txt", DiffMode::SinceReview)
            .await;
        found.unwrap().0.delta_source
    }

    /// Makes the session of `main` look unused for a day longer than it is kept.
    fn age(repo: &Repo) {
        let past = IDLE_TTL.as_millis() + 86_400_000;
        let at = jiff::Timestamp::now().as_millisecond() - i64::try_from(past).unwrap();
        let sql = "UPDATE review_session SET last_used_at = ?1";
        let db = rusqlite::Connection::open(repo.db()).unwrap();
        assert_eq!(db.execute(sql, [at]).unwrap(), 1);
    }

    #[test]
    fn a_review_survives_commits_and_rewrites_until_it_is_left_alone() {
        run(async |ctx| {
            let reviewer = ctx.clone();
            let mut repo = Repo::new(ctx).await;
            repo.write("a.txt", "a\nb\nc\n");
            repo.commit().await;
            repo.git(&["branch", "base"]).await;
            repo.write("a.txt", "a\nb\nc\nd\n");
            let first = repo.commit().await;

            assert_eq!(status(&mut repo).await.kind, "none");
            let review = repo.review().await;
            let record = review
                .mark(&repo.call, "main", "a.txt", true, None)
                .await
                .unwrap();
            assert_eq!(record.blob_oid, repo.blob(&first, "a.txt").await);
            // Unmoved refs answer the next listing's merge base from the cache.
            status(&mut repo).await;
            let asked = repo.merge_bases.load(Ordering::SeqCst);
            status(&mut repo).await;
            assert_eq!(repo.merge_bases.load(Ordering::SeqCst), asked);
            let draft = Draft {
                path: "a.txt",
                range: lr(4, 4),
                body: "why d",
                kind: CommentKind::Question,
            };
            let committed = review
                .add_comment(&repo.call, "main", &first, draft)
                .await
                .unwrap();

            // Uncommitted work is reviewed, then committed.
            repo.write("a.txt", "a\nb\nc\nd\ne\n");
            let working = repo.working().await;
            let paths = ["a.txt".to_owned()];
            working
                .mark(
                    &repo.call,
                    &paths,
                    true,
                    Some(vec![lr(5, 5)]),
                    &BTreeMap::new(),
                )
                .await
                .unwrap();
            let draft = Draft {
                path: "a.txt",
                range: lr(5, 5),
                body: "and e",
                kind: CommentKind::Change,
            };
            let pending = working.add_comment(&repo.call, draft, "").await.unwrap();
            repo.commit().await;
            let working = repo.working().await;
            assert_eq!(working.promote(&repo.call).await.unwrap(), ["a.txt"]);

            let now = status(&mut repo).await;
            assert_eq!(
                (now.kind.as_str(), now.changed_since_review),
                ("full", false)
            );
            let review = repo.review().await;
            let listed = review.comments(&repo.call, "main", None).await.unwrap();
            let places: Vec<_> = listed
                .comments
                .iter()
                .map(|one| (one.id.as_str(), one.origin.as_str(), one.range.start))
                .collect();
            let expected = [
                (committed.id.as_str(), "commit", 4),
                (pending.id.as_str(), "commit", 5),
            ];
            assert_eq!(places, expected);

            // The base moves, the branch is rebased onto it and edited, the old commits go.
            repo.git(&["checkout", "-q", "base"]).await;
            repo.write("other.txt", "o\n");
            repo.commit().await;
            repo.git(&["checkout", "-q", "main"]).await;
            repo.git(&["rebase", "-q", "base"]).await;
            repo.write("a.txt", "a\nb\nc\nd\ne\nf\n");
            repo.amend().await;
            repo.prune().await;

            assert_eq!(source(&mut repo).await, "slow");
            assert!(status(&mut repo).await.changed_since_review);
            let review = repo.review().await;
            let replied = review
                .reply(&repo.call, "main", &committed.id, "because")
                .await
                .unwrap();
            assert_eq!(replied.anchor, CommentAnchor::STALE);
            assert_eq!(replied.replies.len(), 1);

            age(&repo);
            let store = repo.reviews.store();
            assert_eq!(store.sweep(&reviewer).await.unwrap(), 1);
            assert_eq!(status(&mut repo).await.kind, "none");
            let review = repo.review().await;
            let listed = review.comments(&repo.call, "main", None).await.unwrap();
            assert!(listed.comments.is_empty());
        });
    }
}
