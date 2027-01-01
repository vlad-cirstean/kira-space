//! The environment of a child.

use kira_process::run::Env;

use crate::lookup::drop_env;
use crate::opencode::facts::SESSION_ENV;

pub(super) fn scrub(environ: Env) -> Env {
    drop_env(environ, &SESSION_ENV)
}
