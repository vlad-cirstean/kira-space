//! Which engine to talk to, in the docker CLI's order.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use kira_base::digest::sha256_hex;
use kira_files::Service as Files;
use kira_process::shell::quote;
use kira_wire::docker::{ContextInfo, Endpoint};
use percent_encoding::percent_decode_str;
use serde::Deserialize;
use url::Url;

use super::cli_context::CliContext;
use super::error::EngineError;
use super::tls::TlsFiles;

const DEFAULT: &str = "default";
const DEFAULT_SOCKET: &str = "/var/run/docker.sock";
const HOME_SOCKETS: [&str; 4] = [
    ".docker/run/docker.sock",
    ".colima/default/docker.sock",
    ".orbstack/run/docker.sock",
    ".rd/docker.sock",
];
const META_MAX: u64 = 1 << 20;

/// The process state resolution reads.
#[derive(Clone, Debug, Default)]
pub struct Env {
    pub vars: BTreeMap<String, String>,
    pub home: PathBuf,
    /// The socket tried before those under home.
    pub default_socket: PathBuf,
    /// Where `docker` is looked for when `PATH` has none.
    pub docker_places: Vec<PathBuf>,
}

impl Env {
    /// This process's.
    pub fn host() -> Self {
        let vars: BTreeMap<String, String> = std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        let home = PathBuf::from(vars.get("HOME").cloned().unwrap_or_default());
        let mut docker_places: Vec<PathBuf> = [
            "/usr/local/bin/docker",
            "/opt/homebrew/bin/docker",
            "/usr/bin/docker",
            "/Applications/Docker.app/Contents/Resources/bin/docker",
        ]
        .iter()
        .map(PathBuf::from)
        .collect();
        if !home.as_os_str().is_empty() {
            docker_places.extend(
                [".docker", ".orbstack", ".rd"].map(|dir| home.join(dir).join("bin/docker")),
            );
        }
        Self {
            vars,
            home,
            default_socket: DEFAULT_SOCKET.into(),
            docker_places,
        }
    }

    /// A set, non-empty variable.
    pub fn var(&self, name: &str) -> Option<String> {
        self.vars
            .get(name)
            .filter(|value| !value.is_empty())
            .cloned()
    }

    pub(crate) fn child_env(&self) -> kira_process::Env {
        self.vars
            .iter()
            .map(|(name, value)| (name.into(), value.into()))
            .collect()
    }

    pub(crate) fn config_dir(&self) -> PathBuf {
        self.var("DOCKER_CONFIG")
            .map_or_else(|| self.home.join(".docker"), PathBuf::from)
    }

    pub(crate) fn exists(&self, path: &Path) -> bool {
        Files::host().exists(path).unwrap_or(false)
    }
}

/// Where and how to connect.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Unix(PathBuf),
    /// Accepted as a host; every call on it fails.
    Npipe,
    /// `authority` is `host:port`.
    Tcp {
        authority: String,
    },
    Tls {
        authority: String,
        files: TlsFiles,
        skip_verify: bool,
    },
    Ssh {
        argv: Vec<String>,
    },
}

#[derive(Clone, Debug)]
pub struct Resolved {
    pub endpoint: Endpoint,
    pub target: Target,
    /// The path of a `tcp` host, put before each request's; "" for none.
    pub prefix: String,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Meta {
    #[serde(rename = "Name")]
    name: String,
    #[serde(rename = "Metadata")]
    metadata: Option<Metadata>,
    #[serde(rename = "Endpoints")]
    endpoints: Option<BTreeMap<String, MetaEndpoint>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Metadata {
    #[serde(rename = "Description")]
    description: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct MetaEndpoint {
    #[serde(rename = "Host")]
    host: String,
    #[serde(rename = "SkipTLSVerify")]
    skip_tls_verify: bool,
}

fn fail(message: String) -> EngineError {
    EngineError::transport(io::Error::other(message))
}

fn read_meta(path: &Path) -> Result<Option<Meta>, String> {
    let files = Files::host();
    match files.read(path, META_MAX) {
        Ok((raw, _)) => serde_json::from_slice(&raw)
            .map(Some)
            .map_err(|error| format!("has invalid meta.json: {error}")),
        Err(error) if error.kind() == kira_files::Kind::NotFound => Ok(None),
        Err(error) => Err(error.to_string()),
    }
}

fn context_meta(env: &Env, name: &str) -> Result<MetaEndpoint, EngineError> {
    let path = env
        .config_dir()
        .join("contexts/meta")
        .join(sha256_hex(name.as_bytes()))
        .join("meta.json");
    let meta = match read_meta(&path) {
        Ok(Some(meta)) => meta,
        Ok(None) => return Err(fail(format!("docker context {name:?} not found"))),
        Err(cause) if cause.starts_with("has ") => {
            return Err(fail(format!("docker context {name:?} {cause}")));
        }
        Err(cause) => return Err(fail(format!("read docker context {name:?}: {cause}"))),
    };
    meta.endpoints
        .and_then(|mut endpoints| endpoints.remove("docker"))
        .filter(|endpoint| !endpoint.host.is_empty())
        .ok_or_else(|| fail(format!("docker context {name:?} has no docker endpoint")))
}

fn context_tls(env: &Env, name: &str) -> TlsFiles {
    let dir = env
        .config_dir()
        .join("contexts/tls")
        .join(sha256_hex(name.as_bytes()))
        .join("docker");
    let found = |file: &str| Some(dir.join(file)).filter(|path| env.exists(path));
    TlsFiles {
        ca: found("ca.pem"),
        cert: found("cert.pem"),
        key: found("key.pem"),
    }
}

fn env_tls(env: &Env) -> TlsFiles {
    let Some(dir) = env.var("DOCKER_CERT_PATH").map(PathBuf::from) else {
        return TlsFiles::default();
    };
    TlsFiles {
        ca: Some(dir.join("ca.pem")),
        cert: Some(dir.join("cert.pem")),
        key: Some(dir.join("key.pem")),
    }
}

/// One host string as a target, with the endpoint facts it implies.
fn host_target(
    host: &str,
    files: TlsFiles,
    tls_wanted: bool,
    skip_verify: bool,
) -> Result<Resolved, EngineError> {
    let invalid = || fail(format!("invalid docker host {host:?}"));
    let url = Url::parse(host).map_err(|_| invalid())?;
    let mut endpoint = Endpoint {
        host: host.to_owned(),
        secure: true,
        ..Endpoint::default()
    };
    let mut prefix = String::new();
    let target = match url.scheme() {
        "unix" => Target::Unix(host.trim_start_matches("unix://").into()),
        "npipe" => Target::Npipe,
        "ssh" => {
            endpoint.remote = true;
            Target::Ssh {
                argv: ssh_argv(&url).ok_or_else(invalid)?,
            }
        }
        scheme @ ("tcp" | "http" | "https") => {
            endpoint.remote = true;
            let name = url.host_str().ok_or_else(invalid)?;
            url.path().trim_end_matches('/').clone_into(&mut prefix);
            let secured = files.any() || tls_wanted || scheme == "https";
            let standard = if secured { 443 } else { 80 };
            let port = url.port().or_else(|| url.port_or_known_default());
            let authority = format!("{name}:{}", port.unwrap_or(standard));
            if secured {
                endpoint.secure = !skip_verify;
                Target::Tls {
                    authority,
                    files,
                    skip_verify,
                }
            } else {
                endpoint.secure = false;
                Target::Tcp { authority }
            }
        }
        other => return Err(fail(format!("unsupported docker host scheme {other:?}"))),
    };
    Ok(Resolved {
        endpoint,
        target,
        prefix,
    })
}

/// A percent-encoded URL part as its text, or `None` when that is no UTF-8.
fn decoded(part: &str) -> Option<String> {
    let text = percent_decode_str(part).decode_utf8().ok()?;
    Some(text.into_owned())
}

/// `ssh` as the docker CLI starts it, or `None` for a URL it refuses. ssh joins the words after
/// the host for the remote shell, so each is quoted for it.
fn ssh_argv(url: &Url) -> Option<Vec<String>> {
    let host = url.host_str().filter(|host| !host.is_empty())?;
    if url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return None;
    }
    let mut argv: Vec<String> = ["ssh", "-o", "ConnectTimeout=30", "-T"]
        .map(str::to_owned)
        .into();
    if !url.username().is_empty() {
        argv.extend(["-l".to_owned(), decoded(url.username())?]);
    }
    if let Some(port) = url.port() {
        argv.extend(["-p".to_owned(), port.to_string()]);
    }
    argv.extend(["--".to_owned(), host.trim_matches(['[', ']']).to_owned()]);
    let mut remote = vec!["docker".to_owned()];
    let path = decoded(url.path())?;
    if !path.is_empty() && path != "/" {
        remote.push(format!("--host=unix://{path}"));
    }
    remote.extend(["system", "dial-stdio"].map(str::to_owned));
    argv.extend(remote.iter().map(|word| quote(word)));
    Some(argv)
}

fn from_context(env: &Env, name: &str, source: &str) -> Result<Resolved, EngineError> {
    let meta = context_meta(env, name)?;
    let mut resolved = host_target(
        &meta.host,
        context_tls(env, name),
        false,
        meta.skip_tls_verify,
    )
    .map_err(|error| fail(format!("docker context {name:?}: {error}")))?;
    resolved.endpoint.context = name.to_owned();
    resolved.endpoint.source = source.to_owned();
    Ok(resolved)
}

fn from_env_host(env: &Env, host: &str, source: &str) -> Result<Resolved, EngineError> {
    let verify = env.var("DOCKER_TLS_VERIFY").is_some();
    let files = env_tls(env);
    let skip_verify = !verify && files.any();
    let mut resolved = host_target(host, files, verify, skip_verify)
        .map_err(|error| fail(format!("DOCKER_HOST: {error}")))?;
    resolved.endpoint.context = DEFAULT.to_owned();
    resolved.endpoint.source = source.to_owned();
    Ok(resolved)
}

async fn current_context(env: &Env, cli: &CliContext) -> String {
    match env.var("DOCKER_CONTEXT") {
        Some(name) => name,
        None => cli.name(env).await,
    }
}

/// `selected` is the context chosen in the app, "" for automatic. Then `DOCKER_HOST`,
/// `DOCKER_CONTEXT` or the CLI's context, the default socket, and the sockets under home.
pub async fn resolve(env: &Env, selected: &str, cli: &CliContext) -> Result<Resolved, EngineError> {
    let chosen_default = selected == DEFAULT;
    if !selected.is_empty() && !chosen_default {
        return from_context(env, selected, "selected");
    }
    if let Some(host) = env.var("DOCKER_HOST") {
        let source = if chosen_default { "selected" } else { "env" };
        return from_env_host(env, &host, source);
    }
    if selected.is_empty() {
        let name = current_context(env, cli).await;
        if !name.is_empty() && name != DEFAULT {
            return from_context(env, &name, "context");
        }
    }
    let mut source = if chosen_default {
        "selected"
    } else {
        "default"
    };
    let mut socket = env.default_socket.clone();
    if !env.exists(&socket)
        && let Some(found) = HOME_SOCKETS
            .iter()
            .map(|relative| env.home.join(relative))
            .find(|path| env.exists(path))
    {
        socket = found;
        source = "probe";
    }
    let host = format!("unix://{}", socket.display());
    Ok(Resolved {
        endpoint: Endpoint {
            context: DEFAULT.to_owned(),
            host,
            source: source.to_owned(),
            secure: true,
            remote: false,
        },
        target: Target::Unix(socket),
        prefix: String::new(),
    })
}

/// Every docker context, "default" first, the rest sorted; unreadable ones left out.
pub async fn list_contexts(
    env: &Env,
    selected: &str,
    cli: &CliContext,
) -> Result<Vec<ContextInfo>, EngineError> {
    let mut current = selected.to_owned();
    if current.is_empty() {
        current = current_context(env, cli).await;
    }
    if current.is_empty() {
        current = DEFAULT.to_owned();
    }
    let default = ContextInfo {
        name: DEFAULT.to_owned(),
        host: env
            .var("DOCKER_HOST")
            .unwrap_or_else(|| format!("unix://{}", env.default_socket.display())),
        description: "Current DOCKER_HOST based configuration".to_owned(),
        current: current == DEFAULT,
    };
    let dir = env.config_dir().join("contexts/meta");
    let entries = match Files::host().read_dir(&dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == kira_files::Kind::NotFound => return Ok(vec![default]),
        Err(error) => return Err(fail(format!("list docker contexts: {error}"))),
    };
    let mut found: Vec<ContextInfo> = entries
        .iter()
        .filter_map(|entry| {
            let meta = read_meta(&dir.join(&entry.name).join("meta.json")).ok()??;
            if meta.name.is_empty() {
                return None;
            }
            let host = meta
                .endpoints
                .and_then(|mut endpoints| endpoints.remove("docker"))
                .map(|endpoint| endpoint.host)
                .unwrap_or_default();
            Some(ContextInfo {
                current: meta.name == current,
                description: meta
                    .metadata
                    .and_then(|metadata| metadata.description)
                    .unwrap_or_default(),
                name: meta.name,
                host,
            })
        })
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found.insert(0, default);
    Ok(found)
}
