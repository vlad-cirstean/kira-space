//! History search: one streaming scan over the walk's own revisions, so that commits the window has
//! not loaded are found too. The typed pattern never reaches git.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::{Duration, Instant};

use kira_file_search::{CommitFields, Compiled, SearchField, match_commit_fields};
use kira_git_porcelain::log::{SCAN_FIELD_COUNT, log_scan_args, parse_scan_record};
use kira_git_porcelain::records::{FieldGrouper, RecordSplitter};
use kira_svc_gitclient::{Call, Input, Process, Spec, checked};
use kira_wire::codes;
use kira_wire::gitrpc::SearchHit;
use tokio_util::sync::CancellationToken;

use crate::error::GitError;
use crate::git::unreadable;
use crate::walk::Walk;

const DEFAULT_HITS: usize = 200;
const MAX_HITS: usize = 2000;
const BUDGET: Duration = Duration::from_secs(5);
const CHUNK: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Hits returned; the total stays exact past it.
    pub hits: usize,
    pub time: Duration,
}

impl Limits {
    /// Of the limit a window asked for, none or 0 being the default.
    pub fn of(asked: Option<i64>) -> Self {
        let asked = asked.and_then(|limit| usize::try_from(limit).ok());
        Self {
            hits: asked
                .filter(|&limit| limit > 0)
                .map_or(DEFAULT_HITS, |limit| limit.min(MAX_HITS)),
            time: BUDGET,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub hits: Vec<SearchHit>,
    pub total: u64,
    pub scanned: u64,
    /// More commits matched than `hits` holds.
    pub truncated: bool,
    /// The scan reached the end of history inside its time.
    pub complete: bool,
}

fn cancelled() -> GitError {
    GitError::new(codes::GIT_CANCELLED, "context canceled")
}

impl Walk {
    /// A newer search of this walk, or a reset of it, cancels the one running.
    pub async fn search(
        &self,
        call: &Call,
        query: &Compiled,
        limits: Limits,
    ) -> Result<Found, GitError> {
        let superseded = self.supersede_search().await?;
        let entry = self.entry();
        let _permit = tokio::select! {
            biased;
            () = superseded.cancelled() => return Err(cancelled()),
            permit = entry.read_permit(call) => permit?,
        };
        let args = log_scan_args(self.spec());
        let spec = Spec {
            dir: Some(entry.dir().clone()),
            args: args.clone(),
            read_only: true,
            ..Spec::default()
        };
        // Dropping the process, on every early return, stops it.
        let runner = entry.repo.runner();
        let process = runner
            .start(call, &entry.repo.git(), spec, Input::Closed)
            .await
            .map_err(GitError::from)?;
        let scan = Scan {
            query: Arc::new(query.clone()),
            limit: limits.hits,
            deadline: call.ctx.clock().instant() + limits.time,
            superseded,
        };
        scan.run(call, process, &args).await
    }
}

/// What one search keeps through its reads.
struct Scan {
    query: Arc<Compiled>,
    limit: usize,
    deadline: Instant,
    superseded: CancellationToken,
}

impl Scan {
    async fn run(
        self,
        call: &Call,
        mut process: Process,
        args: &[OsString],
    ) -> Result<Found, GitError> {
        // A NUL is the one delimiter a commit message cannot hold.
        let mut splitter = RecordSplitter::new(0);
        let mut grouper = FieldGrouper::new(SCAN_FIELD_COUNT);
        let mut found = Found::default();
        let mut chunk = vec![0; CHUNK];
        loop {
            // The time limit also wakes a read: an ordered walk prints nothing until it is done.
            let left = self
                .deadline
                .saturating_duration_since(call.ctx.clock().instant());
            let read = tokio::select! {
                biased;
                () = self.superseded.cancelled() => return Err(cancelled()),
                () = call.ctx.cancelled() => return Err(cancelled()),
                () = tokio::time::sleep(left) => return Ok(found.cut()),
                read = process.read(&mut chunk) => {
                    read.map_err(|error| GitError::new(codes::GIT_UNKNOWN, error.to_string()))?
                }
            };
            if read == 0 {
                break;
            }
            let fields = splitter.push(&chunk[..read]).map_err(unreadable)?;
            let records = grouper.push(fields);
            if records.is_empty() {
                continue;
            }
            let (query, limit, deadline) = (self.query.clone(), self.limit, self.deadline);
            let ctx = call.ctx.clone();
            let matched = call.ctx.blocking(move || {
                let spent = || ctx.clock().instant() >= deadline;
                match_records(found, &records, &query, limit, spent)
            });
            let (matched, in_time) = matched
                .await
                .map_err(|_| cancelled())?
                .map_err(unreadable)?;
            found = matched;
            if !in_time {
                return Ok(found.cut());
            }
        }
        let broken = if let Some(rest) = splitter.flush() {
            Some(format!(
                "gitsearch: unterminated trailing field at EOF ({} bytes)",
                rest.len()
            ))
        } else {
            let rest = grouper.flush();
            (!rest.is_empty()).then(|| {
                format!(
                    "gitsearch: unterminated trailing record at EOF ({} fields short of a full \
                     record)",
                    rest.len()
                )
            })
        };
        let result = process.wait().await;
        // Git's own failure outranks the partial record it left.
        checked(call, args, result).map_err(GitError::from)?;
        if let Some(broken) = broken {
            return Err(GitError::new(codes::GIT_UNKNOWN, broken));
        }
        found.complete = true;
        found.truncated = found.total > found.hits.len() as u64;
        Ok(found)
    }
}

impl Found {
    /// As a scan stopped by its time: what it saw, marked as partial.
    fn cut(mut self) -> Self {
        self.complete = false;
        self.truncated = self.total > self.hits.len() as u64;
        self
    }
}

/// `false` once the time is up.
fn match_records(
    mut found: Found,
    records: &[Vec<Vec<u8>>],
    query: &Compiled,
    limit: usize,
    spent: impl Fn() -> bool,
) -> Result<(Found, bool), kira_git_porcelain::Error> {
    for fields in records {
        let commit = parse_scan_record(fields)?;
        found.scanned += 1;
        let matched = match_commit_fields(
            CommitFields {
                sha: &commit.sha,
                subject: &commit.subject,
                body: &commit.body,
                author_name: &commit.author.name,
                author_email: &commit.author.email,
                committer_name: &commit.committer.name,
                committer_email: &commit.committer.email,
            },
            query,
        );
        if !matched.is_empty() {
            found.total += 1;
            if found.hits.len() < limit {
                found.hits.push(SearchHit {
                    sha: commit.sha,
                    subject: commit.subject,
                    author_name: commit.author.name,
                    author_email: commit.author.email,
                    author_time: commit.author.timestamp,
                    fields: matched
                        .into_iter()
                        .map(|field: SearchField| field.as_str().to_owned())
                        .collect(),
                });
            }
        }
        if spent() {
            return Ok((found, false));
        }
    }
    Ok((found, true))
}

#[cfg(test)]
#[path = "search_tests.rs"]
mod tests;
