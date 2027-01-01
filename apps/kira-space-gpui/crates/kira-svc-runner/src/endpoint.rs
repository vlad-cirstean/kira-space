//! A launch's environment as the runner's agent needs it: the runner's hook endpoint in place of
//! the desktop's.

use kira_runner_proto::message::HookEnvReply;

const HOOK_SOCKET: &str = "KIRA_AGENT_HOOK_SOCKET";
const HOOK_TOKEN: &str = "KIRA_AGENT_HOOK_TOKEN";

/// Variables whose values name files of this machine.
const DESKTOP_ONLY: [&str; 1] = ["KIRA_AGENT_CURL"];

fn named(entry: &str, names: &[&str]) -> bool {
    let name = entry.split_once('=').map(|(name, _)| name);
    name.is_some_and(|name| names.contains(&name))
}

/// `env` holds `NAME=value` entries. An empty one means the hook listener is off: nothing
/// reports, and no endpoint is added.
pub fn endpoint(env: &[String], runner: &HookEnvReply, on_host: bool) -> Vec<String> {
    let mut out: Vec<String> = env
        .iter()
        .filter(|entry| !named(entry, &[HOOK_SOCKET, HOOK_TOKEN]))
        .filter(|entry| !(on_host && named(entry, &DESKTOP_ONLY)))
        .cloned()
        .collect();
    if !env.is_empty() {
        out.push(format!("{HOOK_SOCKET}={}", runner.socket));
        out.push(format!("{HOOK_TOKEN}={}", runner.token));
    }
    out
}
