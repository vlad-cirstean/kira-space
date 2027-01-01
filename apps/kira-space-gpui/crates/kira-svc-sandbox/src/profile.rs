//! The Seatbelt profile text of a policy. Later rules win, so sections run from broad allows to
//! specific denies. The text is compared byte for byte with recorded profiles.

use std::fmt::Write as _;
use std::path::Path;

use kira_svc_agents::sandbox::{harden_read_dirs, harden_read_files};

use crate::error::SandboxError;
use crate::policy::{Access, GENERATOR_VERSION, Policy, dedupe, join, text, under};
use crate::runtime::Runtime;

const SHELL_RC: [&str; 7] = [
    ".zshenv",
    ".zprofile",
    ".zshrc",
    ".zlogin",
    ".bashrc",
    ".bash_profile",
    ".profile",
];

/// The profile of `policy` on the machine `runtime` tells of.
pub fn profile(policy: &Policy, runtime: &Runtime) -> Result<String, SandboxError> {
    let home = runtime.home.as_str();
    let mut out = Sbpl::default();
    out.line("(version 1)");
    out.line(&format!(
        ";; {GENERATOR_VERSION} run={} access={} network={}",
        policy.run_id,
        policy.access.as_str(),
        policy.network.as_str()
    ));
    if !policy.ports.is_empty() {
        let ports: Vec<String> = policy.ports.iter().map(u16::to_string).collect();
        out.line(&format!(";; loopback ports: {}", ports.join(",")));
    }
    out.line("(allow default)");

    out.section("escapes");
    out.line("(deny appleevent-send)");
    out.rule(
        "deny",
        "mach-lookup",
        &[
            global_name("com.apple.coreservices.launchservicesd"),
            format!("(global-name-prefix {})", quote("com.apple.lsd.")),
            global_name("com.apple.pasteboard.1"),
        ],
    );
    out.line("(deny signal)");
    out.line("(allow signal (target same-sandbox))");

    out.section("reads");
    let mut deny_read = vec![subpath("/Users"), subpath("/Volumes")];
    if !home.is_empty() && !under(home, "/Users") && !under(home, "/Volumes") {
        deny_read.push(subpath(home));
    }
    out.rule("deny", "file-read-data", &deny_read);
    out.rule(
        "allow",
        "file-read-data",
        &dedupe(&read_allows(policy, runtime)?),
    );
    if policy.harden && !home.is_empty() {
        // A toolchain tree granted by its bin folder still holds secrets.
        let mut deny = Vec::new();
        for dir in harden_read_dirs(Path::new(home)) {
            deny.push(subpath(&text(&dir)?));
        }
        for file in harden_read_files(Path::new(home)) {
            deny.push(literal(&text(&file)?));
        }
        out.rule("deny", "file-read-data", &deny);
    }

    out.section("writes");
    out.line("(deny file-write*)");
    let mut allow_write = vec![
        literal("/dev/null"),
        literal("/dev/zero"),
        literal("/dev/tty"),
        literal("/dev/dtracehelper"),
        regex("^/dev/ttys[0-9]+$"),
        regex("^/dev/fd/"),
        subpath(&policy.scratch),
        subpath(&policy.cache),
    ];
    for dir in [&runtime.user_temp, &runtime.user_cache] {
        if !dir.is_empty() {
            allow_write.push(subpath(dir));
        }
    }
    if !home.is_empty() {
        allow_write.extend(agent_config(runtime)?);
    }
    out.rule("allow", "file-write*", &allow_write);
    if !policy.allow.is_empty() {
        out.section("allow paths");
        out.rule("allow", "file-write*", &subpaths(&policy.allow));
    }

    if policy.access == Access::Write {
        out.section("worktrees");
        out.rule("allow", "file-write*", &subpaths(&policy.write));
        git_rules(&mut out, policy);
    }

    if !policy.deny_write.is_empty() {
        out.section("read-only files");
        out.rule("deny", "file-write*", &literals(&policy.deny_write));
    }

    protect_writes(&mut out, runtime, policy.harden)?;

    out.section("network");
    if !policy.network_on() {
        out.line("(deny network*)");
        // Loopback only on the run's own ports: a blanket localhost or unix socket allow reaches
        // Docker's socket, the runner's socket and any local service without auth.
        for port in &policy.ports {
            out.line(&format!(
                "(allow network-outbound (remote ip \"localhost:{port}\"))"
            ));
        }
        out.line("(allow network-bind network-inbound (local ip \"localhost:*\"))");
    }
    // Docker's engine socket is a root-equivalent API for the user: closed with network on too.
    out.rule("deny", "network-outbound", &docker_sockets(home));
    if policy.harden && !runtime.ssh_auth_sock.is_empty() {
        out.line(&format!(
            "(deny network-outbound (remote unix-socket (path-literal {})))",
            quote(&runtime.ssh_auth_sock)
        ));
    }
    Ok(out.0)
}

/// Every path the profile admits again for reading under the broad home deny.
fn read_allows(policy: &Policy, runtime: &Runtime) -> Result<Vec<String>, SandboxError> {
    let mut out = Vec::new();
    let home = runtime.home.as_str();
    if !home.is_empty() {
        out.extend(agent_config(runtime)?);
        out.push(literal(&join(home, ".gitconfig")));
        // Literals, not the folder: git's store helper keeps `credentials` beside them.
        for file in ["config", "ignore", "attributes"] {
            out.push(literal(&join(home, &format!(".config/git/{file}"))));
        }
        for file in SHELL_RC {
            out.push(literal(&join(home, file)));
        }
        out.push(subpath(&join(home, "Library/Keychains")));
    }
    out.extend(subpaths(&runtime.path_prefixes));
    if let Some(prefix) = &runtime.agent.install_prefix {
        out.push(subpath(&text(prefix)?));
    }
    out.extend(subpaths(&policy.read));
    out.extend(subpaths(&policy.allow));
    out.extend(subpaths(&policy.write));
    for git in &policy.git {
        out.push(subpath(&git.git_dir));
        if git.linked() {
            out.push(subpath(&git.common_dir));
        }
    }
    out.push(subpath(&policy.scratch));
    out.push(subpath(&policy.cache));
    if !policy.config_dir.is_empty() {
        out.push(regex(&format!(
            r"^{}/{}-([0-9]+\.mcp|app\.[a-z]+)\.json$",
            quote_meta(&policy.config_dir),
            quote_meta(&policy.run_id)
        )));
    }
    if !policy.context_dir.is_empty() {
        out.push(subpath(&policy.context_dir));
    }
    out.extend(literals(&policy.read_files));
    Ok(out)
}

fn agent_config(runtime: &Runtime) -> Result<Vec<String>, SandboxError> {
    let needs = &runtime.agent;
    let mut out = Vec::new();
    for dir in &needs.config_dirs {
        out.push(subpath(&text(dir)?));
    }
    out.extend(
        needs
            .config_files
            .iter()
            .map(|file| regex(&format!("^{}", quote_meta(file)))),
    );
    Ok(out)
}

fn protect_writes(out: &mut Sbpl, runtime: &Runtime, harden: bool) -> Result<(), SandboxError> {
    let home = runtime.home.as_str();
    if home.is_empty() {
        return Ok(());
    }
    let needs = &runtime.agent;
    let mut protect = Vec::new();
    if let Some(first) = needs.config_dirs.first() {
        let first = text(first)?;
        for file in &needs.protect_files {
            protect.push(literal(&join(&first, &text(file)?)));
        }
        for dir in &needs.protect_dirs {
            protect.push(subpath(&join(&first, &text(dir)?)));
        }
    }
    if harden {
        protect.push(subpath(&join(home, "Library/Keychains")));
    }
    out.section("protections");
    out.rule("deny", "file-write*", &protect);
    Ok(())
}

/// Lets the run write each writable worktree's git common dir except the hook and config files,
/// which git runs or reads outside the sandbox, and the pointer files that make git read another
/// config. A pointer file is denied rewrite and create but not unlink: `git worktree remove`
/// deletes them. The common dir and its worktrees folder also deny unlink, which is Seatbelt's
/// rename source, so neither moves aside; a worktree's own admin folder cannot, since removing it
/// is the same operation.
fn git_rules(out: &mut Sbpl, policy: &Policy) {
    if policy.git_common.is_empty() {
        return;
    }
    out.section("git");
    out.rule("allow", "file-write*", &subpaths(&policy.git_common));
    for common in &policy.git_common {
        out.rule(
            "deny",
            "file-write*",
            &[
                subpath(&join(common, "hooks")),
                literal(&join(common, "config")),
            ],
        );
    }
    out.rule(
        "deny",
        "file-write-data file-write-create",
        &literals(&policy.git_protect),
    );
    let mut anchors = Vec::new();
    for common in &policy.git_common {
        anchors.push(literal(common));
        anchors.push(literal(&join(common, "worktrees")));
    }
    out.rule("deny", "file-write-unlink", &anchors);
}

fn docker_sockets(home: &str) -> Vec<String> {
    let mut paths = vec![
        "/var/run/docker.sock".to_owned(),
        "/private/var/run/docker.sock".to_owned(),
    ];
    if !home.is_empty() {
        paths.push(join(home, ".docker/run/docker.sock"));
    }
    paths
        .iter()
        .map(|path| format!("(remote unix-socket (path-literal {}))", quote(path)))
        .collect()
}

/// A string literal of the profile language.
fn quote(text: &str) -> String {
    let mut out = String::from('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// `text` as a pattern that matches it alone. The `regex` library's escape marks more characters,
/// and the recorded profiles hold only these.
fn quote_meta(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn subpath(path: &str) -> String {
    format!("(subpath {})", quote(path))
}

fn literal(path: &str) -> String {
    format!("(literal {})", quote(path))
}

fn regex(pattern: &str) -> String {
    format!("(regex #\"{pattern}\")")
}

fn global_name(name: &str) -> String {
    format!("(global-name {})", quote(name))
}

fn subpaths(paths: &[String]) -> Vec<String> {
    paths.iter().map(|path| subpath(path)).collect()
}

fn literals(paths: &[String]) -> Vec<String> {
    paths.iter().map(|path| literal(path)).collect()
}

#[derive(Default)]
struct Sbpl(String);

impl Sbpl {
    fn line(&mut self, line: &str) {
        self.0.push_str(line);
        self.0.push('\n');
    }

    fn section(&mut self, name: &str) {
        // Writing to a String cannot fail.
        writeln!(self.0, "\n;; {name}").ok();
    }

    /// Writes nothing when there is nothing to name: a rule without a filter would cover all.
    fn rule(&mut self, verb: &str, operation: &str, filters: &[String]) {
        if filters.is_empty() {
            return;
        }
        self.0.push('(');
        self.0.push_str(verb);
        self.0.push(' ');
        self.0.push_str(operation);
        for filter in filters {
            self.0.push_str("\n  ");
            self.0.push_str(filter);
        }
        self.0.push_str(")\n");
    }
}
