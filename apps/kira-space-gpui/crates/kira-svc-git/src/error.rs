//! A session's failure as the wire answers it.

use kira_messages::message::Message;
use kira_messages::messages::catalog::backend::{
    SPACE_ADE_BRANCH_MISSING_BODY, SPACE_GITRPC_FILE_NOT_IN_COMMIT_BODY,
    SPACE_GITRPC_GIT_UNAVAILABLE_BODY, SPACE_GITRPC_PARENT_OUT_OF_RANGE_BODY,
    SPACE_GITRPC_PATH_ESCAPES_ROOT_BODY, SPACE_GITRPC_REPO_NOT_OPEN_BODY,
    SPACE_GITRPC_STASH_NOT_FOUND_BODY,
};
use kira_service::ServiceError;
use kira_svc_gitsession::GitError;
use kira_wire::codes;

pub(crate) fn catalog(code: &str, text: Message) -> ServiceError {
    ServiceError::text(code, text.text())
}

pub(crate) fn repo_not_open() -> ServiceError {
    catalog(codes::CONFLICT, SPACE_GITRPC_REPO_NOT_OPEN_BODY)
}

pub(crate) fn git_unavailable() -> ServiceError {
    catalog(codes::GIT_UNAVAILABLE, SPACE_GITRPC_GIT_UNAVAILABLE_BODY)
}

/// The text a caller's mistake is answered with, by the session's words for it.
fn caller_text(message: &str) -> Option<Message> {
    Some(match message {
        "gitsession: parentIndex is out of range" => SPACE_GITRPC_PARENT_OUT_OF_RANGE_BODY,
        "gitsession: path is not one of this commit's changed files" => {
            SPACE_GITRPC_FILE_NOT_IN_COMMIT_BODY
        }
        "gitsession: path escapes the repository root" => SPACE_GITRPC_PATH_ESCAPES_ROOT_BODY,
        "gitsession: branch not found" => SPACE_ADE_BRANCH_MISSING_BODY,
        "gitsession: no stash entry matches this sha" => SPACE_GITRPC_STASH_NOT_FOUND_BODY,
        _ => return None,
    })
}

pub(crate) fn git(error: GitError) -> ServiceError {
    match error.code() {
        // A request that raced a close or a teardown, which the client tells from a server fault.
        codes::CONFLICT => repo_not_open(),
        code => match caller_text(error.message()).filter(|_| code == codes::BAD_REQUEST) {
            Some(text) => catalog(code, text),
            None => ServiceError::new(code, error.message()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_repository_and_a_git_failure_keep_their_codes() {
        let closed = git(GitError::torn_down());
        assert_eq!(closed.code, codes::CONFLICT);
        assert_eq!(closed.message, SPACE_GITRPC_REPO_NOT_OPEN_BODY.text());
        let failed = git(GitError::new(codes::GIT_TIMEOUT, "git log: timed out"));
        assert_eq!(
            (failed.code.as_str(), failed.message.as_str()),
            (codes::GIT_TIMEOUT, "git log: timed out")
        );
    }
}
