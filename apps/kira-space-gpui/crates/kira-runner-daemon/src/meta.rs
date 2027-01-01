//! `<session folder>/session.json`: what the daemon needs after its own restart.

use std::io;
use std::path::Path;

use kira_files::{Service, WriteOptions};
use kira_runner_proto::message::Tag;
use kira_runner_proto::payload::ExitPayload;
use serde::{Deserialize, Serialize};

const FILE: &str = "session.json";

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct Meta {
    pub(crate) mode: String,
    pub(crate) digest: String,
    /// The child's pid, which is also its process group. 0 before the child started.
    pub(crate) pid: i32,
    /// When the child started, 0 when unknown.
    pub(crate) start_ms: i64,
    pub(crate) exited: bool,
    pub(crate) exit: Option<ExitPayload>,
    pub(crate) tag: Tag,
}

impl Meta {
    pub(crate) fn read(dir: &Path) -> io::Result<Self> {
        let bytes = std::fs::read(dir.join(FILE))?;
        serde_json::from_slice(&bytes).map_err(io::Error::from)
    }

    /// Replaces the file atomically, readable by the owner only.
    pub(crate) fn write(&self, dir: &Path) -> io::Result<()> {
        let bytes = serde_json::to_vec(self)?;
        Service::host_private()
            .write(&dir.join(FILE), &bytes, &WriteOptions::default())
            .map(drop)
            .map_err(io::Error::other)
    }

    pub(crate) fn remove(dir: &Path) -> io::Result<()> {
        match std::fs::remove_file(dir.join(FILE)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }
}
