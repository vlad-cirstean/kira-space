//! The operation-log record of one operation of a repository; its git runs are its steps.

use std::sync::Arc;

use kira_svc_gitclient::Call;
use kira_svc_oplog::{Meta, Op, category, status};
use kira_wire::codes;

use crate::entry::RepoEntry;
use crate::error::GitError;

impl RepoEntry {
    fn meta(&self, kind: &str) -> Meta {
        let root = self.dir();
        let name = root.file_name().unwrap_or_default();
        Meta {
            category: category::GIT.to_owned(),
            kind: kind.to_owned(),
            repo_root: root.to_string_lossy().into_owned(),
            repo_name: name.to_string_lossy().into_owned(),
            ..Meta::default()
        }
    }

    /// `call` with a record of `kind` that its runs are steps of.
    pub(crate) fn recorded(&self, call: &Call, kind: &str) -> Call {
        let origin = call.origin.clone().unwrap_or_default();
        let op = self.log().map(|log| log.start(&origin, self.meta(kind)));
        Call {
            op: op.map(Arc::new),
            ..call.clone()
        }
    }
}

/// `failed` is the refusal the result carries: its kind and text.
pub(crate) fn finish(op: Option<&Op>, failed: Option<(&str, &str)>, error: Option<&GitError>) {
    let Some(op) = op else { return };
    match (error, failed) {
        (Some(error), _) if error.code() == codes::GIT_CANCELLED => {
            op.finish(status::CANCELLED, "");
        }
        (Some(error), _) => op.finish(status::ERROR, error.message()),
        (None, Some(("Cancelled", _))) => op.finish(status::CANCELLED, ""),
        (None, Some((_, message))) => op.finish(status::ERROR, message),
        (None, None) => op.finish(status::OK, ""),
    }
}
