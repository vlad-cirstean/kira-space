//! What a plan resolved and a run starts from. Types that hold a value have no derived `Debug`.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use kira_base::mask::Masker;
use kira_svc_agents::provider::Provider;
use kira_wire::Secret;
use kira_wire::scriptruns::{Preview, RunArgs, RunParam, Trigger};
use kira_wire::scripts::{CustomScript, Dir, Smart};

/// How to plan a run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunMode {
    /// The caller holds the branch claim, so the busy check is skipped.
    pub claimed: bool,
    /// A normal script also needs the branch free.
    pub headless: bool,
    /// A report only: the MCP check never waits on a cold server list; a start checks again.
    pub informational: bool,
    /// The provider a resumed smart run is pinned to; empty means the active one.
    pub provider: String,
}

/// The secret values of one run and the masker over them.
#[derive(Default)]
pub struct Secrets {
    values: Vec<Secret>,
    masker: Masker,
}

impl Secrets {
    pub fn new(values: Vec<Secret>) -> Self {
        let masker = Masker::new(values.iter().map(|value| value.0.as_str()));
        Self { values, masker }
    }

    /// For the seal of a run that may outlive this process, and for nothing else.
    pub fn values(&self) -> &[Secret] {
        &self.values
    }

    pub fn masker(&self) -> &Masker {
        &self.masker
    }
}

impl fmt::Debug for Secrets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secrets([hidden])")
    }
}

/// A hold on a branch, released on drop.
#[must_use = "dropping releases the branch"]
pub struct Claim(Option<Box<dyn FnOnce() + Send + Sync>>);

impl Claim {
    pub fn new(release: impl FnOnce() + Send + Sync + 'static) -> Self {
        Self(Some(Box::new(release)))
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

/// A run resolved and ready to start.
pub struct Planned {
    pub script: CustomScript,
    pub dir: Dir,
    /// As the run records them; a secret one reads as the mask.
    pub params: Vec<RunParam>,
    /// The child's extra environment.
    pub env: Vec<(String, Secret)>,
    pub secrets: Secrets,
    /// The full prompt a smart run sends.
    pub sent: String,
    pub smart: Smart,
    pub mcp: Vec<String>,
    pub preview: Preview,
    pub claim: Option<Claim>,
    /// As asked, typed secrets included.
    pub args: RunArgs,
    pub mode: RunMode,
    pub trigger: Trigger,
    /// The conversation a resumed smart run continues, and the run it came from.
    pub resume: String,
    pub resumed_from: String,
    /// Pinned at plan time; `None` without a usable one, and the preview carries the blocker.
    pub agent: Option<Arc<dyn Provider>>,
    pub provider: String,
    pub timeout: Duration,
    /// `timeout` as the script words it.
    pub timeout_text: String,
}
