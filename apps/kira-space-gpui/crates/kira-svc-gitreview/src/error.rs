use std::fmt;

use kira_service::ServiceError;
use kira_svc_gitsession::GitError;

/// Why a review request failed. The service that answers windows picks the text of each.
#[derive(Debug)]
pub enum ReviewError {
    /// The store was closed under the request.
    StoreClosed,
    BranchNotFound,
    /// Base and branch share no history.
    UnrelatedHistories,
    /// Only a text file has lines to mark.
    RangedMarkNeedsText,
    CommentNeedsText,
    CommentRangePastEnd,
    /// The file is no longer what the client was shown.
    WorkingChanged,
    /// No stored comment has the id.
    CommentGone,
    Git(GitError),
    Storage(ServiceError),
}

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StoreClosed => f.write_str("gitreview: store closed"),
            Self::BranchNotFound => f.write_str("gitreview: branch not found"),
            Self::UnrelatedHistories => f.write_str("gitreview: base and branch share no history"),
            Self::RangedMarkNeedsText => {
                f.write_str("gitreview: a ranged mark requires a text file")
            }
            Self::CommentNeedsText => f.write_str("gitreview: a comment requires a text file"),
            Self::CommentRangePastEnd => {
                f.write_str("gitreview: comment range is past the end of the file")
            }
            Self::WorkingChanged => f.write_str("gitreview: the worktree file changed"),
            Self::CommentGone => f.write_str("gitreview: no such comment"),
            Self::Git(error) => error.fmt(f),
            Self::Storage(error) => f.write_str(&error.message),
        }
    }
}

impl std::error::Error for ReviewError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Git(error) => Some(error),
            _ => None,
        }
    }
}

impl From<GitError> for ReviewError {
    fn from(error: GitError) -> Self {
        Self::Git(error)
    }
}

impl From<ServiceError> for ReviewError {
    fn from(error: ServiceError) -> Self {
        Self::Storage(error)
    }
}
