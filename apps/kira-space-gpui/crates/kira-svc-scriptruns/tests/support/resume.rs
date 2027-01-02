//! Resumes over the doubles, with no agent settings, context or hermetic launch.

use std::path::PathBuf;
use std::sync::Arc;

use kira_agent_texts::Defaults;
use kira_svc_scriptruns::launches::Launches;
use kira_svc_scriptruns::resume::Resume;
use kira_svc_scriptruns::seams::{Replan, RunStore, Scripts, WallTimer};
use tokio_util::sync::CancellationToken;

pub(crate) fn resume(
    store: Arc<dyn RunStore>,
    scripts: Arc<dyn Scripts>,
    replan: Arc<dyn Replan>,
    clock: Arc<dyn WallTimer>,
    home: PathBuf,
) -> Resume {
    Resume {
        store,
        scripts,
        replan,
        agents: crate::agents::selector(),
        texts: Arc::new(Defaults),
        config: None,
        context: None,
        launches: Arc::new(Launches::new(clock)),
        hermetic: Box::new(|| false),
        environ: Vec::new(),
        home,
        app: "Space".to_owned(),
        closing: CancellationToken::new(),
    }
}
