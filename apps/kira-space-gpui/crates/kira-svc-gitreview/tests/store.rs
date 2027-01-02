//! The store alone, over a real file.

mod support;

#[cfg(test)]
mod cases {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::support::run;
    use kira_service::Ctx;
    use kira_svc_gitreview::ranges::{count_lines, expand, normalize, range, subtract, union};
    use kira_svc_gitreview::snapshot::{MAX_SNAPSHOT_BYTES, compress, decompress, snapshot_lines};
    use kira_svc_gitreview::{
        Author, Comment, CommentKind, CommentState, ContentKind, FileRecord, IDLE_TTL, Origin, Put,
        RemovedSource, ReviewError, ReviewState, Sent, Store,
    };

    struct Fixture {
        ctx: Ctx,
        store: Arc<Store>,
        path: PathBuf,
        _folder: tempfile::TempDir,
    }

    impl Fixture {
        fn new(ctx: Ctx) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("review.db");
            let store = Store::new(&ctx, path.clone());
            Self {
                ctx,
                store,
                path,
                _folder: folder,
            }
        }

        /// A second connection, to age rows and to count them.
        fn raw(&self) -> rusqlite::Connection {
            rusqlite::Connection::open(&self.path).unwrap()
        }

        fn count(&self, table: &str) -> i64 {
            let sql = format!("SELECT COUNT(*) FROM {table}");
            self.raw().query_row(&sql, [], |row| row.get(0)).unwrap()
        }

        async fn put(&self, repo: &str, branch: &str, record: FileRecord, content: &[u8]) {
            let item = Put {
                record,
                content: content.to_vec(),
            };
            self.store
                .put_many(&self.ctx, repo, branch, vec![item])
                .await
                .unwrap();
        }

        async fn records(&self, repo: &str, branch: &str) -> usize {
            let found = self.store.records(&self.ctx, repo, branch).await;
            found.unwrap().len()
        }

        fn age(&self, branch: &str) {
            let long_ago = jiff::Timestamp::now().as_millisecond()
                - i64::try_from(IDLE_TTL.as_millis()).unwrap()
                - 3_600_000;
            let sql = "UPDATE review_session SET last_used_at = ?1 WHERE branch = ?2";
            self.raw()
                .execute(sql, rusqlite::params![long_ago, branch])
                .unwrap();
        }
    }

    fn record(path: &str, sha: &str, oid: &str, content: &[u8], lines: i64) -> FileRecord {
        FileRecord {
            path: path.into(),
            state: ReviewState::Full,
            reviewed_at_sha: sha.into(),
            reviewed_at: 1000,
            blob_oid: oid.into(),
            content_kind: ContentKind::Text,
            content_bytes: i64::try_from(content.len()).unwrap(),
            line_count: lines,
            ranges: Vec::new(),
            removal_checked: String::new(),
        }
    }

    fn binary(path: &str) -> FileRecord {
        FileRecord {
            content_kind: ContentKind::Binary,
            ..record(path, "sha1", "oid1", b"", 0)
        }
    }

    fn comment(path: &str, line: i64, body: &str) -> Comment {
        Comment {
            id: String::new(),
            path: path.into(),
            range: range(line, line),
            body: body.into(),
            anchor_sha: "sha".into(),
            anchor_blob_oid: "oid".into(),
            created_at: 5,
            kind: CommentKind::Change,
            state: CommentState::Open,
            replies: Vec::new(),
            sent_at: None,
            origin: Origin::Commit,
            anchor_content: Vec::new(),
        }
    }

    #[test]
    fn normalize_merges_and_drops() {
        let ranges = [
            range(8, 9),
            range(3, 2),
            range(1, 2),
            range(3, 4),
            range(2, 2),
        ];
        assert_eq!(normalize(&ranges), [range(1, 4), range(8, 9)]);
        assert!(normalize(&[range(5, 4)]).is_empty());
    }

    #[test]
    fn union_joins_touching_ranges() {
        assert_eq!(union(&[range(1, 3)], &[range(4, 6)]), [range(1, 6)]);
        assert_eq!(
            union(&[range(1, 3)], &[range(5, 6)]),
            [range(1, 3), range(5, 6)]
        );
    }

    #[test]
    fn subtract_cuts_holes() {
        let all = [range(1, 10)];
        assert_eq!(subtract(&all, &[range(5, 7)]), [range(1, 4), range(8, 10)]);
        assert_eq!(subtract(&all, &[range(1, 2), range(9, 20)]), [range(3, 8)]);
        assert!(subtract(&all, &[range(1, 10)]).is_empty());
        assert_eq!(subtract(&all, &[range(20, 30)]), all);
    }

    #[test]
    fn expand_covers_the_file() {
        assert_eq!(expand(3), [range(1, 3)]);
        assert!(expand(0).is_empty());
        assert!(expand(-1).is_empty());
    }

    #[test]
    fn count_lines_counts_each_line_once() {
        assert_eq!(count_lines(&[range(1, 3), range(2, 5), range(8, 8)]), 6);
    }

    #[test]
    fn snapshot_lines_keep_an_unterminated_last_line() {
        let text = b"a\nb\nc";
        assert_eq!(snapshot_lines(text, &range(2, 3)), b"b\nc");
        assert_eq!(snapshot_lines(text, &range(1, 1)), b"a\n");
        assert!(snapshot_lines(text, &range(4, 9)).is_empty());
    }

    #[test]
    fn decompress_rejects_oversized_stream_without_full_inflate() {
        let packed = compress(&vec![0; 4 << 20]).unwrap();
        assert!(decompress(&packed, 10).is_err());
        let past = i64::try_from(MAX_SNAPSHOT_BYTES).unwrap() + 1;
        assert!(decompress(&packed, past).is_err());
        assert!(decompress(&packed, -1).is_err());
        let short = compress(b"abc").unwrap();
        assert!(decompress(&short, 4).is_err());
        assert_eq!(decompress(&short, 3).unwrap(), b"abc");
    }

    #[test]
    fn store_branches() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            f.put("repo-a", "feature-1", binary("a.txt"), b"").await;
            f.put("repo-a", "feature-2", binary("a.txt"), b"").await;
            f.put("repo-b", "other", binary("a.txt"), b"").await;
            let mut found = f.store.branches(&f.ctx, "repo-a").await.unwrap();
            found.sort();
            assert_eq!(found, ["feature-1", "feature-2"]);
            let none = f.store.branches(&f.ctx, "repo-none").await.unwrap();
            assert!(none.is_empty());
        });
    }

    #[test]
    fn store_put_record_round_trip() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let first = b"line one\nline two\nline three\n";
            f.put(
                "repo",
                "feature",
                record("a.txt", "sha1", "oid1", first, 3),
                first,
            )
            .await;
            let found = f.store.record(&f.ctx, "repo", "feature", "a.txt").await;
            let (found, content) = found.unwrap().unwrap();
            assert_eq!((found.blob_oid.as_str(), found.line_count), ("oid1", 3));
            assert_eq!(content.unwrap(), first);
            assert_eq!(f.records("repo", "feature").await, 1);

            let second = b"line one\nline two\nline three\nline four\n";
            f.put(
                "repo",
                "feature",
                record("a.txt", "sha2", "oid2", second, 4),
                second,
            )
            .await;
            let all = f.store.records(&f.ctx, "repo", "feature").await.unwrap();
            assert_eq!(all.len(), 1);
            assert_eq!(all["a.txt"].blob_oid, "oid2");
            assert_eq!(all["a.txt"].line_count, 4);
        });
    }

    #[test]
    fn store_unmarking_part_of_a_full_file_demotes_it() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let text = b"ten lines of content\n";
            let full = record("b.txt", "sha1", "oid1", text, 10);
            f.put("repo", "feature", full.clone(), text).await;
            let partial = FileRecord {
                state: ReviewState::Partial,
                ranges: subtract(&expand(10), &[range(5, 7)]),
                ..full
            };
            f.put("repo", "feature", partial, text).await;
            let found = f.store.record(&f.ctx, "repo", "feature", "b.txt").await;
            let (found, _) = found.unwrap().unwrap();
            assert_eq!(found.state, ReviewState::Partial);
            assert_eq!(found.ranges, [range(1, 4), range(8, 10)]);
        });
    }

    #[test]
    fn store_delete_leaves_session_row_alone() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            f.put("repo", "feature", binary("a.txt"), b"").await;
            f.store
                .delete(&f.ctx, "repo", "feature", "a.txt")
                .await
                .unwrap();
            assert_eq!(f.records("repo", "feature").await, 0);
            assert_eq!(f.count("review_session"), 1);
            f.store.touch(&f.ctx, "repo", "feature").await.unwrap();
        });
    }

    #[test]
    fn store_purge_cascades() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let text = b"hello\nworld\n";
            let partial = FileRecord {
                state: ReviewState::Partial,
                ranges: vec![range(1, 1)],
                ..record("a.txt", "sha1", "oid1", text, 2)
            };
            f.put("repo", "feature", partial.clone(), text).await;
            f.store.purge(&f.ctx, "repo", "feature").await.unwrap();
            assert_eq!(f.records("repo", "feature").await, 0);
            assert_eq!(f.count("review_range"), 0);
            f.put("repo", "feature", partial, text).await;
            assert_eq!(f.records("repo", "feature").await, 1);
        });
    }

    #[test]
    fn store_sweep_deletes_only_expired_sessions() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            f.put("repo", "old-branch", binary("a.txt"), b"").await;
            f.put("repo", "fresh-branch", binary("a.txt"), b"").await;
            f.age("old-branch");
            assert_eq!(f.store.sweep(&f.ctx).await.unwrap(), 1);
            assert_eq!(f.records("repo", "old-branch").await, 0);
            assert_eq!(f.records("repo", "fresh-branch").await, 1);
        });
    }

    #[test]
    fn opening_the_file_sweeps_it() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            f.put("repo", "old-branch", binary("a.txt"), b"").await;
            f.age("old-branch");
            let again = Store::new(&f.ctx, f.path.clone());
            let found = again.records(&f.ctx, "repo", "old-branch").await.unwrap();
            assert!(found.is_empty());
        });
    }

    #[test]
    fn store_touch_never_creates_a_session() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            f.store.touch(&f.ctx, "repo", "never-marked").await.unwrap();
            assert_eq!(f.records("repo", "never-marked").await, 0);
            assert_eq!(f.count("review_session"), 0);
        });
    }

    #[test]
    fn pinned_session_survives_sweep_and_purge() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            for branch in ["pinned", "plain"] {
                f.put("r", branch, binary("a.go"), b"").await;
            }
            f.store
                .set_pinned(&f.ctx, "r", "pinned", true)
                .await
                .unwrap();
            f.age("pinned");
            f.age("plain");
            assert_eq!(f.store.sweep(&f.ctx).await.unwrap(), 1);
            f.store.purge(&f.ctx, "r", "pinned").await.unwrap();
            assert_eq!(f.records("r", "pinned").await, 1);
            f.store
                .set_pinned(&f.ctx, "r", "pinned", false)
                .await
                .unwrap();
            f.store.purge(&f.ctx, "r", "pinned").await.unwrap();
            assert_eq!(f.records("r", "pinned").await, 0);
        });
    }

    #[test]
    fn store_close_twice_is_safe_and_store_stays_closed() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            f.store.branches(&f.ctx, "r").await.unwrap();
            f.store.close();
            f.store.close();
            let after = f.store.branches(&f.ctx, "r").await;
            assert!(matches!(after, Err(ReviewError::StoreClosed)));
        });
    }

    #[test]
    fn mark_sent_skips_comment_replied_since_read() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let (store, ctx) = (&f.store, &f.ctx);
            let added = store
                .add_comment(ctx, "repo", "main", comment("a.txt", 1, "note"))
                .await
                .unwrap();
            let mut read = Sent {
                id: added.id.clone(),
                body: added.body.clone(),
                user_replies: 0,
            };
            store
                .user_reply(ctx, "repo", "main", &added.id, "and this")
                .await
                .unwrap();
            for (user_replies, unsent) in [(0, 1), (1, 0)] {
                read.user_replies = user_replies;
                store
                    .mark_sent(ctx, "repo", "main", vec![read.clone()])
                    .await
                    .unwrap();
                let left = store.unsent_comments(ctx, "repo", "main").await.unwrap();
                assert_eq!(left.len(), unsent, "user replies {user_replies}");
            }
        });
    }

    #[test]
    fn an_agent_reply_resolves_only_a_comment_still_as_sent() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let (store, ctx) = (&f.store, &f.ctx);
            let told = Arc::new(AtomicUsize::new(0));
            let count = told.clone();
            store.on_comments(move |_, _| {
                count.fetch_add(1, Ordering::SeqCst);
            });
            let id = store
                .add_comment(ctx, "repo", "main", comment("a.txt", 1, "why"))
                .await
                .unwrap()
                .id;
            let (unsent, resolved) = store.agent_reply(ctx, &id, "because", true).await.unwrap();
            assert!(!resolved);
            assert_eq!(unsent.replies[0].author, Author::Agent);
            let sent = Sent {
                id: id.clone(),
                body: "why".into(),
                user_replies: 0,
            };
            store
                .mark_sent(ctx, "repo", "main", vec![sent])
                .await
                .unwrap();
            let (done, resolved) = store.agent_reply(ctx, &id, "fixed", true).await.unwrap();
            assert!(resolved);
            assert_eq!(done.state, CommentState::Addressed);
            let reopened = store
                .set_comment_state(ctx, "repo", "main", &id, CommentState::Open)
                .await;
            assert!(reopened.unwrap());
            let open = store.comments(ctx, "repo", "main").await.unwrap();
            assert_eq!(open[0].sent_at, None);

            let other = store.set_comment_state(ctx, "repo", "other", &id, CommentState::Open);
            assert!(!other.await.unwrap());
            let gone = store.user_reply(ctx, "repo", "other", &id, "x").await;
            assert!(matches!(gone, Err(ReviewError::CommentGone)));
            assert_eq!(told.load(Ordering::SeqCst), 5);
        });
    }

    #[test]
    fn restored_comments_keep_free_ids_and_replies() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let (store, ctx) = (&f.store, &f.ctx);
            let elsewhere = store
                .add_comment(ctx, "repo", "other", comment("a.txt", 1, "taken"))
                .await
                .unwrap();
            let mut kept = comment("a.txt", 1, "kept");
            kept.id = "mine".into();
            kept.state = CommentState::Addressed;
            kept.sent_at = Some(9);
            kept.origin = Origin::Working;
            kept.anchor_content = b"text\n".to_vec();
            let mut taken = comment("a.txt", 2, "moved");
            taken.id = elsewhere.id.clone();
            store
                .restore_comments(ctx, "repo", "main", vec![kept.clone(), taken])
                .await
                .unwrap();
            let found = store.comments(ctx, "repo", "main").await.unwrap();
            assert_eq!(found[0], kept);
            assert_ne!(found[1].id, elsewhere.id);
            let cleared = store.clear_comments(ctx, "repo", "main").await.unwrap();
            assert_eq!(cleared, 2);
            assert_eq!(f.count("review_comment"), 1);
        });
    }

    #[test]
    fn captured_removed_lines_never_return_once_dismissed() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let (store, ctx) = (&f.store, &f.ctx);
            let source = RemovedSource {
                origin: Origin::Commit,
                path: "a.txt".into(),
                reviewed_at: 1000,
                reviewed_at_sha: "sha1".into(),
                snapshot_key: "oid1".into(),
                content_kind: ContentKind::Text,
            };
            let text = b"a\nb\nc\nd\n";
            let capture = |ranges| {
                store.capture_removed(ctx, "repo", "main", source.clone(), ranges, text.to_vec())
            };
            assert_eq!(capture(vec![range(2, 2)]).await.unwrap(), 0, "no session");
            f.put("repo", "main", binary("z"), b"").await;
            assert_eq!(capture(vec![range(2, 2)]).await.unwrap(), 1);
            assert_eq!(capture(vec![range(2, 3)]).await.unwrap(), 1, "only line 3");
            let blocks = store.removed(ctx, "repo", "main").await.unwrap();
            assert_eq!(blocks[0].text.as_deref(), Some(&b"b\n"[..]));
            let ids: Vec<_> = blocks.into_iter().map(|block| block.id).collect();
            let other = store.dismiss_removed(ctx, "repo", "other", ids.clone());
            assert_eq!(other.await.unwrap(), 0);
            let dismissed = store.dismiss_removed(ctx, "repo", "main", ids);
            assert_eq!(dismissed.await.unwrap(), 2);
            assert_eq!(capture(vec![range(2, 3)]).await.unwrap(), 0);
            assert!(store.removed(ctx, "repo", "main").await.unwrap().is_empty());
        });
    }

    #[test]
    fn an_adopted_session_keeps_its_rows_unless_both_spellings_exist() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            f.put("r", "origin/x", binary("a"), b"").await;
            f.store
                .adopt_session(&f.ctx, "r", "origin/x", "x")
                .await
                .unwrap();
            assert_eq!(f.records("r", "x").await, 1);
            f.put("r", "origin/x", binary("b"), b"").await;
            f.store
                .adopt_session(&f.ctx, "r", "origin/x", "x")
                .await
                .unwrap();
            assert_eq!(f.records("r", "origin/x").await, 1);
            assert_eq!(f.records("r", "x").await, 1);
        });
    }

    /// A file written at schema 8, the released Go layout, with Go's raw deflate.
    #[test]
    fn a_version_8_file_upgrades_and_gives_its_snapshots() {
        run(|ctx| async move {
            let f = Fixture::new(ctx);
            let text = b"one\ntwo\n";
            let schema =
                include_str!("../../kira-svc-store/migrations/review/0008_p557_baseline.sql");
            let old = f.raw();
            old.execute_batch(schema).unwrap();
            old.execute_batch(
                "CREATE TABLE schema_version (version INTEGER NOT NULL);
                 INSERT INTO schema_version VALUES (8);
                 INSERT INTO review_session (id, repo_id, branch, created_at, last_used_at)
                 VALUES (1, 'r', 'b', 1, 32503680000000);
                 INSERT INTO review_comment (id, session_id, path, start_line, end_line, body,
                 anchor_sha, anchor_blob_oid, created_at, reply, replied_at)
                 VALUES ('answered', 1, 'a', 1, 1, 'why?', 's', 'o', 5, 'because', 7),
                 ('plain', 1, 'a', 2, 2, 'fix', 's', 'o', 6, '', NULL);",
            )
            .unwrap();
            // `compress/flate` of `text` at its default level.
            let packed: &[u8] = &[
                0, 8, 0, 247, 255, 111, 110, 101, 10, 116, 119, 111, 10, 3, 0,
            ];
            old.execute(
                "INSERT INTO review_file VALUES (1, 'a', 'full', 's', 5, 'o', 'text', 8, 2, ?1, '')",
                [packed],
            )
            .unwrap();
            drop(old);
            let found = f.store.comments(&f.ctx, "r", "b").await.unwrap();
            assert_eq!(found.len(), 2);
            assert_eq!(found[0].replies[0].body, "because");
            assert_eq!(found[0].replies[0].at, 7);
            assert!(found[1].replies.is_empty());
            let file = f.store.record(&f.ctx, "r", "b", "a").await.unwrap();
            assert_eq!(file.unwrap().1.unwrap(), text);
        });
    }
}
