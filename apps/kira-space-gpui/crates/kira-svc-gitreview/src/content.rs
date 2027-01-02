//! What a file holds at a commit or in a worktree, as the review sorts it.

use kira_base::digest::sha256_hex;
use kira_svc_gitclient::Call;
use kira_svc_gitclient::catfile::{CatError, ObjectInfo};
use kira_svc_gitsession::{RepoEntry, cat_error};

use crate::error::ReviewError;
use crate::records::ContentKind;
use crate::snapshot::MAX_SNAPSHOT_BYTES;

/// A NUL this near the start means binary.
const SNIFF: usize = 8192;

pub(crate) enum Blob {
    Missing,
    /// Over the `cat-file` limit: its bytes were never read.
    TooLarge {
        info: ObjectInfo,
    },
    Found {
        oid: String,
        data: Vec<u8>,
    },
}

pub(crate) async fn read_blob(
    entry: &RepoEntry,
    call: &Call,
    rev: &str,
    path: &str,
) -> Result<Blob, ReviewError> {
    let session = entry.cat_file()?;
    let object = format!("{rev}:{path}");
    // The batch protocol takes a line per question, so a newline asks on its own.
    let read = if object.contains('\n') {
        session.read_one_shot(&call.ctx, &object).await
    } else {
        session.read(&call.ctx, &object).await
    };
    match read {
        Ok((info, data)) => Ok(Blob::Found {
            oid: info.oid,
            data,
        }),
        Err(CatError::Missing) => Ok(Blob::Missing),
        Err(CatError::TooLarge(info)) => Ok(Blob::TooLarge { info }),
        Err(error) => Err(cat_error(error).into()),
    }
}

/// The blob of `path` at `rev`, empty when there is none.
pub(crate) async fn blob_oid(
    entry: &RepoEntry,
    call: &Call,
    rev: &str,
    path: &str,
) -> Result<String, ReviewError> {
    let mut found = entry.blob_oids(call, rev, &[path.to_owned()]).await?;
    Ok(found.pop().flatten().unwrap_or_default())
}

/// Lines, an unterminated last one included.
pub(crate) fn count_lines(content: &[u8]) -> i64 {
    let ends = content.iter().filter(|&&byte| byte == b'\n').count();
    let open = content.last().is_some_and(|&byte| byte != b'\n');
    i64::try_from(ends + usize::from(open)).unwrap_or(i64::MAX)
}

pub(crate) fn looks_binary(content: &[u8]) -> bool {
    content[..content.len().min(SNIFF)].contains(&0)
}

fn size_of(content: &[u8]) -> i64 {
    i64::try_from(content.len()).unwrap_or(i64::MAX)
}

/// One side of a comparison: the text only of a text file, and the content's identity.
#[derive(Clone, Debug)]
pub(crate) struct Content {
    pub(crate) kind: ContentKind,
    pub(crate) text: Vec<u8>,
    pub(crate) bytes: i64,
    /// Empty for an absent file, and for one too large to have been read.
    pub(crate) hash: String,
}

impl Content {
    pub(crate) fn text(text: Vec<u8>) -> Self {
        Self {
            kind: ContentKind::Text,
            bytes: size_of(&text),
            hash: sha256_hex(&text),
            text,
        }
    }

    /// A side that carries no text.
    pub(crate) fn other(kind: ContentKind, bytes: i64) -> Self {
        let hash = match kind {
            ContentKind::Absent => String::new(),
            _ => sha256_hex(format!("{}:{bytes}", kind.as_str()).as_bytes()),
        };
        Self {
            kind,
            text: Vec::new(),
            bytes: if kind == ContentKind::Absent {
                0
            } else {
                bytes
            },
            hash,
        }
    }

    /// Bytes read from git or a file, sorted into the four kinds.
    pub(crate) fn of(data: Vec<u8>) -> Self {
        if data.len() > MAX_SNAPSHOT_BYTES {
            Self::other(ContentKind::TooLarge, size_of(&data))
        } else if looks_binary(&data) {
            Self::other(ContentKind::Binary, size_of(&data))
        } else {
            Self::text(data)
        }
    }

    pub(crate) fn lines(&self) -> i64 {
        count_lines(&self.text)
    }
}

/// `rev:path` and its blob id. A blob over the `cat-file` limit has no hash, so it matches nothing.
pub(crate) async fn content_at(
    entry: &RepoEntry,
    call: &Call,
    rev: &str,
    path: &str,
) -> Result<(Content, String), ReviewError> {
    Ok(match read_blob(entry, call, rev, path).await? {
        Blob::Missing => (Content::other(ContentKind::Absent, 0), String::new()),
        Blob::TooLarge { info } => (
            Content {
                kind: ContentKind::TooLarge,
                text: Vec::new(),
                bytes: 0,
                hash: String::new(),
            },
            info.oid,
        ),
        Blob::Found { oid, data } => (Content::of(data), oid),
    })
}
