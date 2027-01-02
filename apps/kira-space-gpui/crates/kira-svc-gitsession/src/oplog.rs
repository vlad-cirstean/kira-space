//! The operation-log record of one operation of a repository; its git runs are its steps.

use std::sync::Arc;

use kira_svc_gitclient::Call;
use kira_svc_oplog::{Meta, category, status};
use kira_wire::codes;
use kira_wire::gitsession::{OpResult, RemoteOpResult};

use crate::entry::RepoEntry;
use crate::error::GitError;

impl RepoEntry {
    pub(crate) fn meta(&self, kind: &str) -> Meta {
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

/// A result that carries its own refusal.
pub(crate) trait Refusable {
    /// Its kind and text.
    fn refusal(&self) -> Option<(&str, &str)>;
}

impl Refusable for OpResult {
    fn refusal(&self) -> Option<(&str, &str)> {
        let error = self.error.as_ref()?;
        Some((&error.kind, &error.message))
    }
}

impl Refusable for RemoteOpResult {
    fn refusal(&self) -> Option<(&str, &str)> {
        let error = self.error.as_ref()?;
        Some((&error.kind, &error.message))
    }
}

pub(crate) fn finish(call: &Call, result: &Result<impl Refusable, GitError>) {
    let Some(op) = &call.op else { return };
    match result.as_ref().map(Refusable::refusal) {
        Err(error) if error.code() == codes::GIT_CANCELLED => op.finish(status::CANCELLED, ""),
        Err(error) => op.finish(status::ERROR, error.message()),
        Ok(Some(("Cancelled", _))) => op.finish(status::CANCELLED, ""),
        Ok(Some((_, message))) => op.finish(status::ERROR, message),
        Ok(None) => op.finish(status::OK, ""),
    }
}
