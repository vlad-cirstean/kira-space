//! A remote git command with the app's askpass, so that a test sees git's prompts reach the
//! window calls. Not an API for flow tests.

use std::path::Path;

use kira_assembly::GitCredentials;
use kira_service::{Ctx, ServiceError, codes};
use kira_svc_gitclient::{Call, Runner as _, Spec, UserRunner};

/// `git ls-remote <url>`: its stdout, else its stderr as the error.
pub(crate) async fn ls_remote(
    credentials: &GitCredentials,
    ctx: Ctx,
    url: String,
) -> Result<String, ServiceError> {
    let failed = |why: String| ServiceError::new(codes::INTERNAL, why);
    let service = credentials
        .get()
        .ok_or_else(|| failed("no git credentials".into()))?;
    let broker = service
        .broker()
        .ok_or_else(|| failed("no askpass broker".into()))?;
    let (_, cancel) = ctx.cancellable();
    let prompter = service.relay().prompter("", "headless", "demo");
    let operation = broker
        .operation(cancel, prompter)
        .map_err(|error| failed(error.to_string()))?;
    let mut env = broker.env();
    env.extend(operation.env());
    let spec = Spec {
        args: vec!["ls-remote".into(), url.into()],
        read_only: true,
        env,
        session: true,
        ..Spec::default()
    };
    let output = UserRunner::new()
        .run(&Call::new(ctx), Path::new("git"), spec)
        .await
        .map_err(|error| failed(error.to_string()))?;
    if output.code != 0 {
        return Err(failed(String::from_utf8_lossy(&output.stderr).into_owned()));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}
