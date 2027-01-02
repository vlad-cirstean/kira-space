//! Comments and their replies.

use std::collections::HashMap;

use kira_base::ids::new_id;
use kira_service::{Ctx, ServiceError};
use kira_svc_store::{Connection, Transaction};
use kira_wire::gitreview::LineRange;
use rusqlite::{OptionalExtension as _, Row, params};

use super::{Branch, Store, session_id, upsert_session};
use crate::error::ReviewError;
use crate::ranges::range;
use crate::records::{Author, Comment, CommentKind, CommentState, Origin, Reply, Sent};
use crate::snapshot::{compress, decompress_capped};
use crate::sql;

/// The longest comment or reply.
pub const MAX_COMMENT_BYTES: usize = 8 << 10;

/// Line endings as `\n` and no surrounding space; a body empty after it is refused by callers.
pub fn normalize_body(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .to_owned()
}

fn comment(row: &Row<'_>) -> rusqlite::Result<(Comment, Option<Vec<u8>>)> {
    let found = Comment {
        id: row.get(0)?,
        path: row.get(1)?,
        range: range(row.get(2)?, row.get(3)?),
        body: row.get(4)?,
        anchor_sha: row.get(5)?,
        anchor_blob_oid: row.get(6)?,
        created_at: row.get(7)?,
        kind: row.get(8)?,
        state: row.get(9)?,
        sent_at: row.get(10)?,
        origin: row.get(11)?,
        replies: Vec::new(),
        anchor_content: Vec::new(),
    };
    Ok((found, row.get(12)?))
}

fn replies(conn: &Connection, session: i64) -> rusqlite::Result<HashMap<String, Vec<Reply>>> {
    let mut statement = conn.prepare_cached(sql::REPLIES)?;
    let mut rows = statement.query([session])?;
    let mut out: HashMap<String, Vec<Reply>> = HashMap::new();
    while let Some(row) = rows.next()? {
        out.entry(row.get(0)?).or_default().push(Reply {
            id: row.get(1)?,
            author: row.get(2)?,
            body: row.get(3)?,
            at: row.get(4)?,
        });
    }
    Ok(out)
}

fn session_comments(
    conn: &Connection,
    session: i64,
    statement: &str,
) -> Result<Vec<Comment>, ServiceError> {
    let mut replies = replies(conn, session)?;
    let mut statement = conn.prepare_cached(statement)?;
    let rows = statement.query_map([session], comment)?;
    let mut out = Vec::new();
    for row in rows {
        let (mut found, stored) = row?;
        if let Some(stored) = stored.filter(|stored| !stored.is_empty()) {
            found.anchor_content = decompress_capped(&stored)?;
        }
        found.replies = replies.remove(&found.id).unwrap_or_default();
        out.push(found);
    }
    Ok(out)
}

fn insert_comment(tx: &Transaction<'_>, session: i64, new: &Comment) -> Result<(), ServiceError> {
    let content = (new.origin == Origin::Working && !new.anchor_content.is_empty())
        .then(|| compress(&new.anchor_content))
        .transpose()?;
    tx.prepare_cached(sql::ADD_COMMENT)?.execute(params![
        new.id,
        session,
        new.path,
        new.range.start,
        new.range.end,
        new.body,
        new.anchor_sha,
        new.anchor_blob_oid,
        new.created_at,
        new.kind,
        new.state,
        new.sent_at,
        new.origin,
        content,
    ])?;
    Ok(())
}

fn insert_reply(tx: &Transaction<'_>, comment: &str, reply: &Reply) -> rusqlite::Result<()> {
    tx.prepare_cached(sql::ADD_REPLY)?.execute(params![
        reply.id,
        comment,
        reply.author,
        reply.body,
        reply.at
    ])?;
    Ok(())
}

/// `id`, unless it is empty or a row holds it.
fn free_id(tx: &Transaction<'_>, statement: &str, id: &str) -> rusqlite::Result<String> {
    if !id.is_empty() {
        let mut statement = tx.prepare_cached(statement)?;
        let taken = statement.query_row([id], |_| Ok(())).optional()?;
        if taken.is_none() {
            return Ok(id.to_owned());
        }
    }
    Ok(new_id())
}

/// A reply to a comment of the session, then `after`; the comment as it is after both. `None` when
/// the session has no such comment.
fn reply_in(
    tx: &Transaction<'_>,
    session: i64,
    id: &str,
    reply: &Reply,
    after: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<usize>,
) -> Result<Option<(Comment, usize)>, ServiceError> {
    let mut statement = tx.prepare_cached(sql::COMMENT_IN_SESSION)?;
    let found = statement.query_row(params![id, session], |_| Ok(()));
    if found.optional()?.is_none() {
        return Ok(None);
    }
    insert_reply(tx, id, reply)?;
    let changed = after(tx)?;
    let comments = session_comments(tx, session, sql::COMMENTS)?;
    let after = comments.into_iter().find(|comment| comment.id == id);
    Ok(after.map(|comment| (comment, changed)))
}

impl Store {
    /// Stores a new open comment under a new id, making the session.
    pub async fn add_comment(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        new: Comment,
    ) -> Result<Comment, ReviewError> {
        let (branch, now) = (Branch::new(repo, branch), self.now());
        let stored = Comment {
            id: new_id(),
            state: CommentState::Open,
            sent_at: None,
            replies: Vec::new(),
            ..new
        };
        let (key, row) = (branch.clone(), stored.clone());
        self.write(ctx, move |tx| {
            let session = upsert_session(tx, &key, now)?;
            insert_comment(tx, session, &row)
        })
        .await?;
        self.changed(&branch);
        Ok(stored)
    }

    async fn listed(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        statement: &'static str,
    ) -> Result<Vec<Comment>, ReviewError> {
        let branch = Branch::new(repo, branch);
        let found = self.read_session(ctx, &branch, move |conn, session| {
            session_comments(conn, session, statement)
        });
        Ok(found.await?.unwrap_or_default())
    }

    /// Every comment of the branch, by path and stored lines.
    pub async fn comments(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
    ) -> Result<Vec<Comment>, ReviewError> {
        self.listed(ctx, repo, branch, sql::COMMENTS).await
    }

    /// The open comments no send has carried yet.
    pub async fn unsent_comments(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
    ) -> Result<Vec<Comment>, ReviewError> {
        self.listed(ctx, repo, branch, sql::UNSENT_COMMENTS).await
    }

    /// The repository and branch a comment is stored under.
    pub async fn comment_place(
        &self,
        ctx: &Ctx,
        id: &str,
    ) -> Result<Option<(String, String)>, ReviewError> {
        let id = id.to_owned();
        self.read(ctx, move |conn| {
            let mut statement = conn.prepare_cached(sql::COMMENT_PLACE)?;
            let found = statement.query_row([id], |row| Ok((row.get(0)?, row.get(1)?)));
            Ok(found.optional()?)
        })
        .await
    }

    /// The branches of the repository that hold a comment.
    pub async fn commented_branches(
        &self,
        ctx: &Ctx,
        repo: &str,
    ) -> Result<Vec<String>, ReviewError> {
        self.names(ctx, sql::COMMENTED_BRANCHES, repo).await
    }

    /// Runs one change on the branch's comments and tells the hook when it changed any.
    async fn change(
        &self,
        ctx: &Ctx,
        branch: Branch,
        work: impl FnOnce(&Transaction<'_>, i64) -> Result<usize, ServiceError> + Send + 'static,
    ) -> Result<usize, ReviewError> {
        let changed = self.write_session(ctx, &branch, work).await?;
        let changed = changed.unwrap_or_default();
        if changed > 0 {
            self.changed(&branch);
        }
        Ok(changed)
    }

    /// Reopens or addresses a comment; false when the branch has no such one. Reopening clears the
    /// sent stamp, so it goes out again.
    pub async fn set_comment_state(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        id: &str,
        state: CommentState,
    ) -> Result<bool, ReviewError> {
        let id = id.to_owned();
        let changed = self.change(ctx, Branch::new(repo, branch), move |tx, session| {
            let mut statement = tx.prepare_cached(sql::SET_STATE)?;
            Ok(statement.execute(params![state, id, session])?)
        });
        Ok(changed.await? > 0)
    }

    /// Replaces text and kind and clears the sent stamp.
    pub async fn edit_comment(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        id: &str,
        body: &str,
        kind: CommentKind,
    ) -> Result<bool, ReviewError> {
        let (id, body) = (id.to_owned(), body.to_owned());
        let changed = self.change(ctx, Branch::new(repo, branch), move |tx, session| {
            let mut statement = tx.prepare_cached(sql::EDIT_COMMENT)?;
            Ok(statement.execute(params![body, kind, id, session])?)
        });
        Ok(changed.await? > 0)
    }

    /// Turns a working comment into one anchored at a commit.
    pub async fn promote_comment(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        id: &str,
        (anchor_sha, blob_oid, lines): (&str, &str, LineRange),
    ) -> Result<bool, ReviewError> {
        let (id, sha, oid) = (id.to_owned(), anchor_sha.to_owned(), blob_oid.to_owned());
        let changed = self.change(ctx, Branch::new(repo, branch), move |tx, session| {
            let mut statement = tx.prepare_cached(sql::PROMOTE_COMMENT)?;
            let values = params![sha, oid, lines.start, lines.end, id, session];
            Ok(statement.execute(values)?)
        });
        Ok(changed.await? > 0)
    }

    pub async fn remove_comment(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        id: &str,
    ) -> Result<bool, ReviewError> {
        let id = id.to_owned();
        let changed = self.change(ctx, Branch::new(repo, branch), move |tx, session| {
            let mut statement = tx.prepare_cached(sql::REMOVE_COMMENT)?;
            Ok(statement.execute(params![id, session])?)
        });
        Ok(changed.await? > 0)
    }

    /// Removes every comment of the branch and answers how many.
    pub async fn clear_comments(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
    ) -> Result<usize, ReviewError> {
        self.change(ctx, Branch::new(repo, branch), |tx, session| {
            Ok(tx.prepare_cached(sql::CLEAR_COMMENTS)?.execute([session])?)
        })
        .await
    }

    async fn reply(
        &self,
        ctx: &Ctx,
        branch: Branch,
        id: &str,
        (author, body): (Author, &str),
        after: &'static str,
    ) -> Result<(Comment, bool), ReviewError> {
        let reply = Reply {
            id: new_id(),
            author,
            body: body.to_owned(),
            at: self.now(),
        };
        let id = id.to_owned();
        let found = self.write_session(ctx, &branch, move |tx, session| {
            reply_in(tx, session, &id, &reply, |tx| {
                if after.is_empty() {
                    return Ok(0);
                }
                tx.prepare_cached(after)?.execute([&id])
            })
        });
        let (comment, changed) = found.await?.flatten().ok_or(ReviewError::CommentGone)?;
        self.changed(&branch);
        Ok((comment, changed > 0))
    }

    /// An agent's answer. It resolves only when asked and the comment is open and still as sent:
    /// an edit or a reopen since then keeps it open. The flag says whether it resolved.
    pub async fn agent_reply(
        &self,
        ctx: &Ctx,
        id: &str,
        body: &str,
        resolve: bool,
    ) -> Result<(Comment, bool), ReviewError> {
        let place = self.comment_place(ctx, id).await?;
        let (repo, branch) = place.ok_or(ReviewError::CommentGone)?;
        let after = if resolve { sql::RESOLVE_COMMENT } else { "" };
        let branch = Branch::new(&repo, &branch);
        self.reply(ctx, branch, id, (Author::Agent, body), after)
            .await
    }

    /// The owner's answer, which reopens the comment so it goes out with the next send.
    pub async fn user_reply(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        id: &str,
        body: &str,
    ) -> Result<Comment, ReviewError> {
        let branch = Branch::new(repo, branch);
        let (author, after) = (Author::User, sql::REOPEN_COMMENT);
        let (comment, _) = self.reply(ctx, branch, id, (author, body), after).await?;
        Ok(comment)
    }

    /// Replaces the branch's comments, replies, states and sent stamps included. An id stays unless
    /// it is empty or taken.
    pub async fn restore_comments(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        comments: Vec<Comment>,
    ) -> Result<(), ReviewError> {
        let (branch, now) = (Branch::new(repo, branch), self.now());
        let key = branch.clone();
        self.write(ctx, move |tx| {
            let session = upsert_session(tx, &key, now)?;
            tx.prepare_cached(sql::CLEAR_COMMENTS)?.execute([session])?;
            for mut one in comments {
                one.id = free_id(tx, sql::HAS_COMMENT, &one.id)?;
                insert_comment(tx, session, &one)?;
                for reply in &mut one.replies {
                    reply.id = free_id(tx, sql::HAS_REPLY, &reply.id)?;
                    insert_reply(tx, &one.id, reply)?;
                }
            }
            Ok(())
        })
        .await?;
        self.changed(&branch);
        Ok(())
    }

    /// Stamps the comments that still read as they were sent.
    pub async fn mark_sent(
        &self,
        ctx: &Ctx,
        repo: &str,
        branch: &str,
        sent: Vec<Sent>,
    ) -> Result<(), ReviewError> {
        if sent.is_empty() {
            return Ok(());
        }
        let (branch, now) = (Branch::new(repo, branch), self.now());
        let key = branch.clone();
        self.write(ctx, move |tx| {
            let Some(session) = session_id(tx, &key)? else {
                return Ok(());
            };
            let mut statement = tx.prepare_cached(sql::MARK_SENT)?;
            for one in sent {
                statement.execute(params![now, one.id, one.body, session, one.user_replies])?;
            }
            Ok(())
        })
        .await?;
        self.changed(&branch);
        Ok(())
    }
}
