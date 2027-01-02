//! The variables of a script's bound environment, ahead of its params.

use kira_svc_scripts::env_binding::{EnvSource, OFF};
use kira_svc_scripts::model::KIND_SMART;
use kira_wire::scriptruns::EnvVar;
use kira_wire::scripts::CustomScript;

use crate::plan::Draft;

/// Starts the `from_var` of a variable that comes from the environment, not from a param.
pub const FROM_PREFIX: &str = "env:";

/// A binding that does not resolve blocks the run: a run never starts with part of its environment.
/// The error is the source's own text, which holds no value.
pub(crate) async fn apply(
    source: Option<&dyn EnvSource>,
    script: &CustomScript,
    draft: &mut Draft,
) {
    let binding = script.environment.as_str();
    let Some(source) = source else { return };
    if binding.is_empty() || binding == OFF {
        return;
    }
    let read = match source.read(binding, script.kind != KIND_SMART).await {
        Ok(read) => read,
        Err(error) => {
            draft.block(error.to_string());
            return;
        }
    };
    draft.preview.env_secret = read.has_secret;
    draft.preview.env_skipped.extend(read.skipped);
    for var in read.vars {
        let shown = EnvVar {
            name: var.name,
            secret: var.secret,
            from_var: format!("{FROM_PREFIX}{}", read.name),
            ..EnvVar::default()
        };
        draft.variable(shown, &var.value);
    }
}
