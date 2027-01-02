//! What a flow test reads of, and reports to, the fake sandbox enforcer.

use std::sync::Arc;

use kira_service::{Registry, ServiceError, codes};
use kira_svc_sandbox::denials::Denial;
use kira_svc_sandbox::policy::Policy;
use kira_svc_sandbox::testkit::Fake;
use kira_wire::{Method, NoArgs};
use serde::{Deserialize, Serialize};

use crate::test_calls::TestCalls;

const SANDBOX: Method<NoArgs, SandboxState> = Method::new("Test.Sandbox");
const INJECT: Method<(InjectArgs,), Injected> = Method::new("Test.InjectDenial");

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct SandboxState {
    policies: Vec<PolicyDoc>,
    watched_run: String,
}

/// A policy in the field names the tests read.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
struct PolicyDoc {
    #[serde(rename = "RunID")]
    run_id: String,
    access: String,
    write: Vec<String>,
    run_dir: String,
    read: Vec<String>,
    read_given: Vec<String>,
    allow: Vec<String>,
    deny_write: Vec<String>,
    network: String,
    hosts: Vec<String>,
    harden: bool,
    git: Vec<GitDoc>,
    git_common: Vec<String>,
    git_protect: Vec<String>,
    scratch: String,
    cache: String,
    config_dir: String,
    context_dir: String,
    read_files: Vec<String>,
    ports: Vec<u16>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
struct GitDoc {
    worktree: String,
    git_dir: String,
    common_dir: String,
}

impl From<Policy> for PolicyDoc {
    fn from(policy: Policy) -> Self {
        let git = policy.git.into_iter().map(|layout| GitDoc {
            worktree: layout.worktree,
            git_dir: layout.git_dir,
            common_dir: layout.common_dir,
        });
        Self {
            run_id: policy.run_id,
            access: policy.access.as_str().to_owned(),
            write: policy.write,
            run_dir: policy.run_dir,
            read: policy.read,
            read_given: policy.read_given,
            allow: policy.allow,
            deny_write: policy.deny_write,
            network: policy.network.as_str().to_owned(),
            hosts: policy.hosts,
            harden: policy.harden,
            git: git.collect(),
            git_common: policy.git_common,
            git_protect: policy.git_protect,
            scratch: policy.scratch,
            cache: policy.cache,
            config_dir: policy.config_dir,
            context_dir: policy.context_dir,
            read_files: policy.read_files,
            ports: policy.ports,
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct InjectArgs {
    run_id: String,
    op: String,
    target: String,
}

#[derive(Deserialize, Serialize)]
struct Injected {
    watched: bool,
}

fn fake(calls: &TestCalls) -> Result<&Fake, ServiceError> {
    let refused = || ServiceError::new(codes::BAD_REQUEST, "sandbox.mode is not fake".to_owned());
    calls.sandbox.as_deref().ok_or_else(refused)
}

pub(crate) fn register(to: &mut Registry) {
    to.method(SANDBOX, |calls: Arc<TestCalls>, _, _| async move {
        let fake = fake(&calls)?;
        Ok(SandboxState {
            policies: fake.policies().into_iter().map(PolicyDoc::from).collect(),
            watched_run: fake.watched_run().unwrap_or_default(),
        })
    });
    to.method(
        INJECT,
        |calls: Arc<TestCalls>, _, (args,): (InjectArgs,)| async move {
            let denial = Denial::new(&args.op, &args.target, "");
            Ok(Injected {
                watched: fake(&calls)?.inject(&args.run_id, denial),
            })
        },
    );
}
