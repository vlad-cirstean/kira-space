//! A file at HEAD beside the file on disk.

use std::path::Path;
use std::sync::Arc;

use kira_service::{Ctx, ServiceError, codes};
use kira_svc_gitclient::catfile::{self, CatError};
use kira_wire::codeworkspace::{DiffContent, DiffSide, FileStat};

use crate::language::language_for;
use crate::read::{MAX_READ_BYTES, is_binary, read_file_if};
use crate::sessions::Session;

/// What the caller holds: a side that still matches is answered `unchanged`, with no text.
#[derive(Clone, Debug, Default)]
pub struct DiffGate {
    pub worktree: Option<FileStat>,
    pub head_oid: String,
}

fn side(kind: &str) -> DiffSide {
    DiffSide {
        kind: kind.to_owned(),
        limit_bytes: MAX_READ_BYTES as i64,
        ..DiffSide::default()
    }
}

/// HEAD against the worktree. No status field: a missing side says added or deleted.
///
/// # Errors
///
/// A closed session, a name outside the root, and a file or git that cannot be read.
pub async fn read_diff(
    ctx: &Ctx,
    session: &Arc<Session>,
    name: &str,
    gate: DiffGate,
) -> Result<DiffContent, ServiceError> {
    let catfile = session.catfile(ctx).map_err(|_| closed())?;
    let (reading, rel) = (session.clone(), name.to_owned());
    let known = gate.worktree;
    let worktree = ctx
        .blocking(move || {
            let files = reading.files()?;
            files.path(Path::new(&rel))?;
            read_file_if(&files, &rel, known.as_ref())
        })
        .await??;
    let head = read_head(ctx, &catfile, &format!("HEAD:{name}"), &gate.head_oid)
        .await
        .map_err(|error| {
            ServiceError::new(
                codes::INTERNAL,
                format!("codeworkspace: read diff HEAD side: {error}"),
            )
        })?;
    Ok(DiffContent {
        path: name.to_owned(),
        language: language_for(name).to_owned(),
        head,
        worktree: DiffSide {
            kind: worktree.kind,
            text: worktree.text,
            bytes: worktree.bytes,
            limit_bytes: worktree.limit_bytes,
            stat: worktree.stat,
            oid: String::new(),
        },
        content_hash: String::new(),
    })
}

pub(crate) fn closed() -> ServiceError {
    ServiceError::text(
        codes::CONFLICT,
        kira_messages::messages::catalog::backend::SPACE_CODE_WORKSPACE_WORKSPACE_CLOSED_BODY
            .text(),
    )
}

async fn read_head(
    ctx: &Ctx,
    catfile: &catfile::Session,
    rev: &str,
    known: &str,
) -> Result<DiffSide, CatError> {
    // A newline would answer twice and put the pair out of step.
    let framed = !rev.contains('\n');
    if framed && !known.is_empty() {
        // A failed check falls through to the read, which reports it.
        if let Ok(info) = catfile.check(ctx, rev).await
            && info.oid == known
        {
            return Ok(DiffSide {
                oid: info.oid,
                ..side("unchanged")
            });
        }
    }
    let read = if framed {
        catfile.read(ctx, rev).await
    } else {
        catfile.read_one_shot(ctx, rev).await
    };
    let (info, data) = match read {
        Ok(found) => found,
        Err(CatError::Missing) => return Ok(side("missing")),
        Err(CatError::TooLarge(_)) => return Ok(side("tooLarge")),
        Err(error) => return Err(error),
    };
    let found = DiffSide {
        bytes: info.size as i64,
        oid: info.oid,
        ..side(if is_binary(&data) { "binary" } else { "found" })
    };
    if found.kind == "binary" {
        return Ok(found);
    }
    Ok(DiffSide {
        text: String::from_utf8_lossy(&data).into_owned(),
        ..found
    })
}
