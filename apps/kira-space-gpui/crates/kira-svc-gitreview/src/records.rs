//! What `review.db` holds, as the rest of the crate and its callers see it.

use kira_wire::gitreview::LineRange;
use rusqlite::types::{Assign, FromSql, FromSqlError, FromSqlResult, ToSql, ValueRef};

/// An enum stored as its word.
macro_rules! column_words {
    ($(#[$meta:meta])* $name:ident { $($variant:ident = $word:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {
            $($variant,)+
        }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $word,)+
                }
            }

            pub fn parse(word: &str) -> Option<Self> {
                match word {
                    $($word => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }

        impl FromSql for $name {
            fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
                Self::parse(value.as_str()?).ok_or(FromSqlError::InvalidType)
            }
        }

        impl ToSql for $name {
            fn to_sql(&self, to: Assign<'_>) -> rusqlite::Result<()> {
                self.as_str().to_sql(to)
            }
        }
    };
}

column_words!(
    /// What the content of a snapshot is; only text stores bytes.
    ContentKind {
        Text = "text",
        Binary = "binary",
        TooLarge = "tooLarge",
        Absent = "absent",
    }
);
column_words!(
    /// A file with no record is the third state, so it has no word here.
    ReviewState {
        Full = "full",
        Partial = "partial",
    }
);
column_words!(
    /// `Working` is written against uncommitted content.
    Origin {
        Commit = "commit",
        Working = "working",
    }
);
column_words!(CommentKind {
    Change = "change",
    Question = "question",
});
column_words!(CommentState {
    Open = "open",
    Addressed = "addressed",
});
column_words!(Author {
    Agent = "agent",
    User = "user",
});

/// A file marked as reviewed at a commit.
#[derive(Clone, Debug, PartialEq)]
pub struct FileRecord {
    pub path: String,
    pub state: ReviewState,
    pub reviewed_at_sha: String,
    /// Unix milliseconds.
    pub reviewed_at: i64,
    /// Empty for an absent file.
    pub blob_oid: String,
    pub content_kind: ContentKind,
    /// Of the uncompressed content.
    pub content_bytes: i64,
    /// Of text; 0 otherwise.
    pub line_count: i64,
    /// In the snapshot's numbers; empty when the state is full.
    pub ranges: Vec<LineRange>,
    /// The tip blob last searched for removed reviewed lines.
    pub removal_checked: String,
}

/// A file marked as reviewed with uncommitted content.
#[derive(Clone, Debug, PartialEq)]
pub struct WorkingRecord {
    pub path: String,
    pub state: ReviewState,
    /// The worktree's head when marked; empty before the first commit.
    pub head_sha: String,
    pub reviewed_at: i64,
    /// SHA-256 of the file; empty for an absent one.
    pub content_hash: String,
    pub content_kind: ContentKind,
    pub content_bytes: i64,
    pub line_count: i64,
    pub ranges: Vec<LineRange>,
    pub removal_checked: String,
}

/// A record to write, with the snapshot of a text file.
#[derive(Clone, Debug)]
pub struct Put<R> {
    pub record: R,
    pub content: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub id: String,
    pub author: Author,
    pub body: String,
    pub at: i64,
}

/// A comment in the numbers of the content it was written against; projection happens on read.
#[derive(Clone, Debug, PartialEq)]
pub struct Comment {
    pub id: String,
    pub path: String,
    pub range: LineRange,
    pub body: String,
    pub anchor_sha: String,
    pub anchor_blob_oid: String,
    pub created_at: i64,
    pub kind: CommentKind,
    pub state: CommentState,
    /// Oldest first.
    pub replies: Vec<Reply>,
    pub sent_at: Option<i64>,
    pub origin: Origin,
    /// The file of a working comment; empty otherwise.
    pub anchor_content: Vec<u8>,
}

/// A comment as it went out: the sent stamp lands only while the text and the user's replies are
/// still these.
#[derive(Clone, Debug)]
pub struct Sent {
    pub id: String,
    pub body: String,
    pub user_replies: i64,
}

/// The record a removed block came from.
#[derive(Clone, Debug)]
pub struct RemovedSource {
    pub origin: Origin,
    pub path: String,
    pub reviewed_at: i64,
    pub reviewed_at_sha: String,
    /// The blob of a committed record, the content hash of a working one.
    pub snapshot_key: String,
    pub content_kind: ContentKind,
}

/// Reviewed lines that left the file; a file that is no text has no range.
#[derive(Clone, Debug, PartialEq)]
pub struct RemovedBlock {
    pub id: String,
    pub origin: Origin,
    pub path: String,
    pub reviewed_at_sha: String,
    pub reviewed_at: i64,
    pub removed_at: i64,
    pub content_kind: ContentKind,
    pub range: Option<LineRange>,
    pub text: Option<Vec<u8>>,
}
