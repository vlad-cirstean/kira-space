//! The Rust backend put together: one line per service.

#![forbid(unsafe_code)]

mod cleanup;
mod configsync;
pub mod failure;
mod helper;
mod home;
mod oplog;
mod popups;
mod program;
mod settings;
mod terminals;
mod texts;
mod user_env;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use kira_backend::Backend;
pub use kira_service::{BuildError, Clock, Doors, Running, Service, SystemClock, Upstream};
use kira_service::{Config, log};
use kira_svc_agent_texts::LlmPromptsService;
use kira_svc_agentcfg::service::{
    AgentContextService, AgentSettingsService, Config as AgentSettingsConfig, ContextConfig,
};
use kira_svc_agenthooks::service::{Config as HooksConfig, HooksService, Unheard};
use kira_svc_agentmcp::service::{AgentToolsService, Config as AgentToolsConfig};
use kira_svc_agents::lookup::{LoginShell, process_environ};
pub use kira_svc_agents::mcp::OUTCOME_INSTALL_FAILED;
pub use kira_svc_agents::service::InstallOverride;
use kira_svc_agents::service::{AgentsService, Config as AgentsConfig};
use kira_svc_agents::user_servers::{LIST_TTL, PRESENCE_TTL};
use kira_svc_agents::{claude, opencode};
pub use kira_svc_configsync::apply::{HostWrite, Write as ConfigWrite};
use kira_svc_datamove::{BlockMove, Point};
use kira_svc_docker::DockerService;
pub use kira_svc_docker::Options as DockerOptions;
pub use kira_svc_docker::restore::{BootProbe, Timing as DockerTiming, bridge_probe};
use kira_svc_gitclient::GitLocator;
pub use kira_svc_gitclient::{host_locator, platform_locator};
use kira_svc_oplog::OpLogService;
pub use kira_svc_sandbox::enforcer::Enforcer;
use kira_svc_sandbox::service::SandboxService;
use kira_svc_scripts::service::{CustomScriptsService, Options as ScriptOptions};
pub use kira_svc_secrets::Keyring;
use kira_svc_secrets::{KeySource, ProgramKeys, Secrets};
use kira_svc_settings::{Loaded, SettingsService};
pub use kira_svc_store::{Db, OpenError, ensure_layout, points as upgrade_points};
pub use kira_svc_system::MakeDriver;
use kira_svc_system::keep_awake::platform_driver;
pub use kira_svc_system::keep_awake::{Driver, Lost};
pub use kira_svc_system::local_auth::{Answer, OsAuth};
use kira_svc_system::{Agents, ConsentService, FiguresService, KeepAwakeService, local_auth};
use kira_svc_tabs::TabsService;
use kira_svc_terminal::{Options as TerminalOptions, TerminalService};
use kira_svc_window::{
    AppService, Deps as WindowDeps, LinkService, SystemWoke, WindowClosed, WindowService,
    on_wayland,
};
use tokio::sync::watch;

use crate::cleanup::Cleanup;
pub use crate::helper::run_helper;
use crate::home::Home;
pub use crate::popups::GitCredentials;
use crate::popups::popups;
use crate::program::DataProgram;
pub use crate::program::data_program;
pub use crate::terminals::Terminals;
use crate::terminals::{TerminalMoves, TerminalWindows, TerminalWork};
use crate::texts::TextFeed;
use crate::user_env::UserEnvService;
pub use kira_svc_gitcred::GitCredentialService;
pub use kira_svc_update::UpdateOptions;
use kira_svc_update::UpdateService;
use kira_wire::DATA_SERVICES;

/// Every method of the app.
const KNOWN: &[&str] = kira_wire::METHODS;

/// One field per part a test program replaces, each with its real value by default. A service crate
/// holds no test code.
pub struct Seams {
    pub clock: Arc<dyn Clock>,
    /// Called after each point of an upgrade ([`upgrade_points`]).
    pub upgraded: Arc<dyn Fn(&str) + Send + Sync>,
    /// Where the storage key comes from.
    pub keyring: KeyPlace,
    pub docker: DockerOptions,
    /// Whether the user environment is read from the login shell, not only this process's.
    pub probe_shell: bool,
    /// A Wayland session.
    pub wayland: bool,
    pub update: UpdateOptions,
    /// The system's hold against sleep.
    pub keep_awake: MakeDriver,
    /// The system's consent sheet.
    pub os_auth: Arc<dyn OsAuth>,
    pub agents: AgentSeams,
    /// Replaces this machine's sandbox enforcer.
    pub sandbox: Option<Arc<dyn Enforcer>>,
    /// Where git is looked for.
    pub git: Box<dyn GitLocator>,
    /// How a shared config apply puts one file down.
    pub config_write: Arc<dyn ConfigWrite>,
}

/// What a test program replaces of the agent providers; `None` is the app's own.
#[derive(Default)]
pub struct AgentSeams {
    /// The places probed for each CLI outside the user's home.
    pub claude_system_paths: Option<Vec<PathBuf>>,
    pub opencode_system_paths: Option<Vec<PathBuf>>,
    /// How long a list of the user's own MCP servers is reused.
    pub list_ttl: Option<Duration>,
    pub installer: Option<Arc<dyn InstallOverride>>,
}

/// Where the storage key comes from.
pub enum KeyPlace {
    /// This system's: on macOS read through the data program.
    System,
    /// Read through the data program on any system. For test programs.
    Program,
    Fixed(Keyring),
}

impl Default for Seams {
    fn default() -> Self {
        Self {
            clock: Arc::new(SystemClock),
            upgraded: Arc::new(|_| {}),
            keyring: KeyPlace::System,
            docker: DockerOptions::default(),
            probe_shell: true,
            wayland: on_wayland(),
            update: UpdateOptions::default(),
            keep_awake: Arc::new(platform_driver),
            os_auth: Arc::new(local_auth::System),
            agents: AgentSeams::default(),
            sandbox: None,
            git: platform_locator(),
            config_write: Arc::new(HostWrite),
        }
    }
}

/// The home, locked and upgraded, and what was read from it.
pub struct Opened {
    pub db: Db,
    home: PathBuf,
    settings: Loaded,
    data_missing: bool,
    version: String,
}

/// Locks the home at `home`, backs up and upgrades its databases, and reads the settings, whose
/// log level holds from here on. `app_version` is the program's own, named in the backup. Blocks;
/// call it before [`start`], once the home's folders hold the log ([`ensure_layout`]).
pub fn open(home: &Path, app_version: &str, seams: &Seams) -> Result<Opened, OpenError> {
    let now = seams.clock.now().timestamp();
    // The move of the block's rows reports its own two points.
    let moved = |point| {
        (seams.upgraded)(match point {
            Point::Copied => "copy",
            Point::Compared => "compare",
        });
    };
    let mut mover = BlockMove::new(home, now, &moved);
    let request = kira_svc_store::Request {
        home,
        app_version,
        now,
        upgraded: seams.upgraded.as_ref(),
    };
    let db = kira_svc_store::open_home(&request, Some(&mut mover))?;
    let data_missing = mover.data_was_missing();
    let settings = db
        .blocking_read(kira_svc_settings::load)
        .map_err(|error| OpenError::Settings(Box::new(error)))?;
    log::set_level(settings.log_level());
    // Before anything reads a config folder: an apply that was cut off is taken back.
    if let Err(error) = kira_svc_configsync::apply::recover(home) {
        tracing::warn!(scope = "startup", %error, "sync: recover an interrupted apply");
    }
    Ok(Opened {
        db,
        home: home.to_owned(),
        settings,
        data_missing,
        version: app_version.to_owned(),
    })
}

pub struct Options {
    pub opened: Opened,
    /// What the Go program was started with, to answer its door calls.
    pub doors: Doors,
    /// The Go program, which serves the data services.
    pub upstream: Option<Upstream>,
    pub seams: Seams,
    /// Services of `services` whose other methods the data program answers.
    pub partly: &'static [&'static str],
    /// Services of the program itself, beside the app's.
    pub services: Vec<Arc<dyn Service>>,
    /// What the backend lists as running.
    pub running: Running,
    pub git_credentials: GitCredentials,
    pub terminals: Terminals,
    /// The app's windows outlived a backend that ended: keep their rows.
    pub restarted: bool,
}

impl Options {
    /// Everything but the home at its default.
    pub fn new(opened: Opened) -> Self {
        Self {
            opened,
            doors: Doors::default(),
            upstream: None,
            partly: &[],
            seams: Seams::default(),
            services: Vec::new(),
            running: Running::default(),
            git_credentials: GitCredentials::default(),
            terminals: Terminals::default(),
            restarted: false,
        }
    }
}

fn agents(
    seams: AgentSeams,
    settings: &Arc<SettingsService>,
    clock: &Arc<dyn Clock>,
) -> Arc<AgentsService> {
    let settings = settings.clone();
    Arc::new(AgentsService::new(AgentsConfig {
        environ: process_environ(),
        shell: Arc::new(LoginShell),
        claude_system_paths: seams
            .claude_system_paths
            .unwrap_or_else(claude::default_system_paths),
        opencode_system_paths: seams
            .opencode_system_paths
            .unwrap_or_else(opencode::default_system_paths),
        clock: clock.clone(),
        list_ttl: seams.list_ttl.unwrap_or(LIST_TTL),
        presence_ttl: seams.list_ttl.unwrap_or(PRESENCE_TTL),
        current: Arc::new(move || settings.current().agent.provider.clone()),
        installer: seams.installer,
    }))
}

/// What the agents of terminals report to, call and run in. No launch reaches them yet.
fn agent_runtime(
    home: &Path,
    db: &Db,
    settings: &Arc<SettingsService>,
    agents: &Arc<AgentsService>,
    texts: &Arc<LlmPromptsService>,
    clock: &Arc<dyn Clock>,
    sandbox: Option<Arc<dyn Enforcer>>,
) -> [Arc<dyn Service>; 3] {
    let tools = Arc::new(AgentToolsService::new(AgentToolsConfig {
        home: home.to_owned(),
        db: db.clone(),
        providers: agents.registry(),
        texts: texts.source(),
        space: None,
        orchestrator: None,
        on_finish: None,
        on_call: None,
    }));
    let sandbox = Arc::new(SandboxService::new(
        process_environ(),
        clock.clone(),
        sandbox,
    ));
    let settings = settings.clone();
    let hooks = Arc::new(HooksService::new(HooksConfig {
        providers: agents.registry(),
        dir: None,
        status_line: Arc::new(move || settings.current().agent.usage_enabled),
        answerer: Arc::new(Unheard),
        events: Arc::new(Unheard),
        usage: Arc::new(Unheard),
    }));
    [tools, sandbox, hooks]
}

/// Ends what the Docker service holds for a closed window.
struct DockerWindows(Arc<DockerService>);

impl WindowClosed for DockerWindows {
    fn window_closed(&self, key: &str) {
        self.0.window_closed(key);
    }
}

/// Takes the keep-awake hold again after a sleep.
struct KeepAwakeWake(Arc<KeepAwakeService>);

impl SystemWoke for KeepAwakeWake {
    fn system_woke(&self) {
        self.0.system_woke();
    }
}

/// Starts the backend the app holds.
pub fn start(options: Options) -> Result<Arc<dyn Backend>, BuildError> {
    kira_service::start(config(options, KNOWN))
}

fn config(options: Options, known: &'static [&'static str]) -> Config {
    // First, so that it stops last. Then the app's services, one line each.
    let Opened {
        db,
        home,
        settings,
        data_missing,
        version,
    } = options.opened;
    // Without a data program nothing reads the system's store.
    let source = || -> Option<Arc<dyn KeySource>> {
        options.upstream.as_ref()?;
        Some(Arc::new(ProgramKeys::new(&home, db.clone())))
    };
    let keyring = match options.seams.keyring {
        KeyPlace::System => Keyring::system(source()),
        KeyPlace::Program => Keyring::probe("macos", "", source()),
        KeyPlace::Fixed(keyring) => keyring,
    };
    // Read on first use only.
    let secrets = Arc::new(Secrets::new(keyring));
    let settings = SettingsService::new(db.clone(), settings, Arc::new(settings::ProgramBlock));
    let agents = agents(options.seams.agents, &settings, &options.seams.clock);
    let hermetic = settings.clone();
    let agent_settings = Arc::new(AgentSettingsService::new(AgentSettingsConfig {
        home: home.clone(),
        db: db.clone(),
        secrets: secrets.clone(),
        providers: agents.registry(),
        hermetic: Arc::new(move || hermetic.current().agent.hermetic),
        clock: options.seams.clock.clone(),
    }));
    let context = Arc::new(AgentContextService::new(ContextConfig {
        home: home.clone(),
        db: db.clone(),
        providers: agents.registry(),
        clock: options.seams.clock.clone(),
        settings: agent_settings.store(),
    }));
    let user_env = UserEnvService::new(options.seams.probe_shell);
    let tabs = TabsService::new(db.clone());
    let docker = DockerService::new(db.clone(), options.seams.docker);
    let terminals = TerminalService::new(TerminalOptions {
        app_version: version.clone(),
        ..TerminalOptions::default()
    });
    options.terminals.set(terminals.clone());
    tabs.set_terminals(Arc::new(TerminalMoves(terminals.clone())));
    let counted = terminals.clone();
    let keep_awake = KeepAwakeService::new(
        options.seams.keep_awake,
        Agents {
            changes: terminals.registry().changes(),
            settings: settings.watch(),
            count: Arc::new(move || counted.registry().agents().len()),
        },
    );
    let figures = FiguresService::new(options.seams.clock.clone());
    let consent = ConsentService::new(options.seams.clock.clone(), options.seams.os_auth);
    let windows = WindowService::new(WindowDeps {
        db: db.clone(),
        tabs: tabs.clone(),
        settings: settings.clone(),
        wayland: options.seams.wayland,
        restarted: options.restarted,
        closed: vec![
            Arc::new(DockerWindows(docker.clone())),
            Arc::new(TerminalWindows(terminals.clone())),
        ],
        woke: vec![Arc::new(KeepAwakeWake(keep_awake.clone()))],
        work: vec![Arc::new(TerminalWork(terminals.clone()))],
    });
    let popups = popups(
        &home,
        &settings,
        &options.seams.clock,
        &options.git_credentials,
        windows.clone(),
    );
    windows.set_router(popups.router.clone());
    windows.set_notifier(popups.notifier.clone());
    let runtime = agent_runtime(
        &home,
        &db,
        &settings,
        &agents,
        &popups.texts,
        &options.seams.clock,
        options.seams.sandbox,
    );
    let sync = configsync::config_sync(configsync::Parts {
        home: &home,
        db: &db,
        clock: &options.seams.clock,
        settings: &settings,
        agent: &agent_settings,
        credentials: popups.credentials.clone(),
        windows: &windows,
        texts: &popups.texts,
        git: options.seams.git,
        write: options.seams.config_write,
    });
    let scripts = CustomScriptsService::new(ScriptOptions {
        home: &home,
        db: db.clone(),
        secrets: secrets.clone(),
        clock: options.seams.clock.clone(),
        models: agents.registry().models(),
    });
    let held: Arc<dyn Service> = Arc::new(Home::new(db.clone(), secrets.clone()));
    let log = OpLogService::new(
        db.clone(),
        options.seams.clock.clone(),
        Arc::new(oplog::Days(settings.clone())),
        Arc::new(oplog::ProgramCancel),
    );
    // Closed at once without a data program, which drops its end.
    let (go, said) = watch::channel(String::new());
    let user = std::env::home_dir().unwrap_or_default();
    let update: Arc<dyn Service> = UpdateService::new(&version, &user, options.seams.update);
    let about: Arc<dyn Service> = AppService::new(version, home.clone(), said);
    let links: Arc<dyn Service> = Arc::new(LinkService);
    let data_program = options.upstream.is_some().then(|| {
        let cleanup = Cleanup {
            db,
            oplog: log.clone(),
            tabs: tabs.clone(),
            data_missing,
        };
        let texts = TextFeed::new(popups.texts.clone());
        DataProgram::new(&home, secrets, texts, cleanup, options.restarted, go)
    });
    // Terminals stop before what records them and their output.
    let mut services: Vec<Arc<dyn Service>> =
        vec![held, settings, tabs, log, docker, update, about, links];
    // Terminals also stop before the hooks, which then still take what a dying agent posts.
    services.extend(runtime);
    services.push(terminals);
    services.extend([keep_awake as Arc<dyn Service>, figures, consent]);
    services.push(agents);
    services.push(agent_settings);
    services.push(context);
    services.extend(popups.services);
    match scripts {
        Ok(scripts) => services.push(scripts),
        // The run file schema is built in, so this is a defect; the rest of the app still runs.
        Err(error) => tracing::error!(scope = "startup", %error, "runs: schema"),
    }
    services.push(sync);
    // A stop runs newest first: the windows before what they write to.
    services.push(windows);
    // After what it is answered from, so that its start finds them ready.
    services.extend(data_program.map(|program| program as Arc<dyn Service>));
    // After the program, so that a quit ends the probe before it waits for the program.
    services.push(user_env);
    services.extend(options.services);
    Config {
        services,
        data: DATA_SERVICES,
        partly: options.partly,
        known,
        upstream: options.upstream,
        clock: options.seams.clock,
        running: options.running,
        doors: options.doors,
        ..Config::default()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use kira_backend::fake::{Fake, FakeHost};
    use kira_backend::{CallError, codes};
    use kira_service::NOT_PORTED;
    use kira_wire::Json;

    use super::*;

    #[test]
    fn every_method_has_exactly_one_answerer() {
        let names = KNOWN;
        assert!(
            names.contains(&"LifecycleService.QuitStatus"),
            "no method list"
        );
        let data = Fake::new();
        data.answer_later();
        let upstream = Some(Upstream::new(data.clone()));
        let home = tempfile::tempdir().unwrap();
        let opened = open(home.path(), "0.0.0", &Seams::default()).unwrap();
        let options = Options {
            upstream,
            ..Options::new(opened)
        };
        let backend = kira_service::start(config(options, names)).unwrap();
        // For the calls that reach the app, such as opening a window.
        backend.serve_host(Arc::new(FakeHost::default()));
        let mut relayed = BTreeSet::new();
        for &name in names {
            let call = backend.call_raw(name, Json::Array(Vec::new()));
            let service = name.split_once('.').unwrap().0;
            if DATA_SERVICES.contains(&service) {
                relayed.insert(name);
                // Dropped here: the data program answers nothing in this test.
                continue;
            }
            match call.wait_blocking() {
                Err(CallError::Remote(error)) => {
                    assert_ne!(error.code, codes::UNKNOWN_METHOD, "{name}");
                    if error.code == NOT_PORTED {
                        assert_eq!(error.message, format!("{name} is not ported yet"));
                    }
                }
                // A Rust service answered.
                Ok(_) => {}
                Err(error) => panic!("{name}: {error}"),
            }
        }
        for service in DATA_SERVICES {
            assert!(
                relayed
                    .iter()
                    .any(|name| name.starts_with(&format!("{service}."))),
                "{service} is no service of the app"
            );
        }
        backend.shutdown();
    }
}
