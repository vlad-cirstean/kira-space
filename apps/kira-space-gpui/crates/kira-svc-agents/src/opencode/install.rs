//! OpenCode has no command that adds a server, and Kira never writes the user's config: an
//! install answers the block to paste.

use std::collections::BTreeMap;
use std::path::Path;

use futures_util::future::BoxFuture;
use kira_messages::messages::catalog::backend::CORE_AGENT_OPENCODE_MANUAL_INSTALL_BODY;
use kira_wire::door::{InstallResult, InstallStatus};
use serde::Serialize;
use tokio_util::sync::CancellationToken;

use crate::lookup::Cli;
use crate::mcp::{Installer, OUTCOME_INSTALL_FAILED, OUTCOME_NOT_FOUND, install_status};

pub struct OpencodeInstaller {
    cli: Cli,
}

#[derive(Serialize)]
struct Snippet<'a> {
    mcp: BTreeMap<&'a str, Remote<'a>>,
}

#[derive(Serialize)]
struct Remote<'a> {
    enabled: bool,
    headers: BTreeMap<&'static str, String>,
    #[serde(rename = "type")]
    kind: &'static str,
    url: &'a str,
}

const PLACEHOLDER: (&str, &str) = ("Authorization", "Bearer <token printed by HELPER>");

/// A placeholder stands where the helper's token goes, never a secret.
fn snippet(name: &str, url: &str, helper_path: &Path) -> String {
    let (header, value) = PLACEHOLDER;
    let value = value.replace("HELPER", &helper_path.to_string_lossy());
    let server = Remote {
        enabled: true,
        headers: BTreeMap::from([(header, value)]),
        kind: "remote",
        url,
    };
    let mcp = BTreeMap::from([(name, server)]);
    serde_json::to_string(&Snippet { mcp }).unwrap_or_default()
}

impl OpencodeInstaller {
    pub fn new(cli: Cli) -> Self {
        Self { cli }
    }
}

impl Installer for OpencodeInstaller {
    fn status(&self) -> InstallStatus {
        install_status(self.cli.find())
    }

    fn install<'a>(
        &'a self,
        _cancel: &'a CancellationToken,
        _name: &'a str,
        _url: &'a str,
        _helper_path: &'a Path,
    ) -> BoxFuture<'a, InstallResult> {
        Box::pin(async move {
            let found = self.cli.find();
            let (outcome, detail) = match found.path {
                Some(_) => (
                    OUTCOME_INSTALL_FAILED,
                    CORE_AGENT_OPENCODE_MANUAL_INSTALL_BODY.text(),
                ),
                None => (OUTCOME_NOT_FOUND, ""),
            };
            InstallResult {
                outcome: outcome.to_owned(),
                detail: detail.to_owned(),
                probed: found.probed,
            }
        })
    }

    fn command(&self, name: &str, url: &str, helper_path: &Path) -> String {
        snippet(name, url, helper_path)
    }
}
