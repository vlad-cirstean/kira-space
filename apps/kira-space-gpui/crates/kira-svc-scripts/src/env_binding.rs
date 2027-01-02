//! Which global environment a run reads, and what it gets from it.

use std::sync::LazyLock;

use futures_util::future::BoxFuture;
use regex::Regex;

use crate::model::StoreError;

pub const OFF: &str = "off";
pub const ACTIVE: &str = "active";

static BINDING: LazyLock<Option<Regex>> =
    LazyLock::new(|| Regex::new("^(off|active|[a-z0-9][a-z0-9-]{0,63})$").ok());

/// Off, active or an environment id (its file stem).
pub fn valid(binding: &str) -> bool {
    BINDING.as_ref().is_some_and(|re| re.is_match(binding))
}

/// One variable a run reads. A secret's value is for the run's environment and its masker only,
/// so this has no `Debug` and no `Serialize`.
#[derive(Clone)]
pub struct RunEnvVar {
    pub name: String,
    pub value: String,
    pub secret: bool,
}

/// What a binding gives one run.
#[derive(Clone, Default)]
pub struct RunEnv {
    /// The environment's name for labels; empty when the binding is off.
    pub name: String,
    pub vars: Vec<RunEnvVar>,
    /// Names not exported: not valid as an environment name, starting with `KIRA_`, or a secret
    /// of a smart run.
    pub skipped: Vec<String>,
    /// The bound environment holds a secret, exported or not.
    pub has_secret: bool,
}

/// Answers a binding. `shell` is a normal script, which gets secrets; else a smart run, which
/// gets plain values only.
pub trait EnvSource: Send + Sync {
    fn read<'a>(
        &'a self,
        binding: &'a str,
        shell: bool,
    ) -> BoxFuture<'a, Result<RunEnv, StoreError>>;
}
