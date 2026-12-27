//! One window's Docker state: what is selected, the reads it draws from and the calls it makes.
//! Alive only while the Docker module shows: leaving it, or a window out of sight, drops the watch
//! and the stats feed.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use gpui::{App, AppContext as _, Context, Entity, Subscription, WindowId};
use kira_core::behaviour::action::{AsyncAction, held};
use kira_core::log::fire;
use kira_core::mode::ModeStore;
use kira_core::per_window::PerWindow;
use kira_core::persisted::Persisted;
use kira_core::view::toasts::toast_error;
use kira_query::client::{self, CallError, Keep};
use kira_query::error::{error_text, is_retryable};
use kira_query::hub;
use kira_query::key::{Key, Prefix};
use kira_query::query::Query;
use kira_ui::timer::{Debounce, Interval};
use kira_wire::Method;
use kira_wire::bridge as b;
use kira_wire::channels as w;
use kira_wire::docker::{
    Container, ContainerDetail, ContainerSize, ContextInfo, DiskUsage, EditSpec, IdArgs, Image,
    InspectArgs, InspectResult, ListArgs, Network, RestoreState, StatsArgs, StatsSample, Status,
    StatusArgs, UseContextArgs, Volume, WindowArgs,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::edit_store::Edits;
use super::exec::Execs;

const SECTION_KEY: &str = "kira.docker.section";
const SHOW_STOPPED_KEY: &str = "kira.docker.showStopped";
const COLLAPSED_KEY: &str = "kira.docker.collapsedGroups";
const DISK_KEY: &str = "kira.docker.diskUsage";
const DISK_SCOPES: usize = 5;
/// Samples kept per container for the sparkline.
const HISTORY: usize = 60;
/// Re-read while the engine is not answering, the web's fast poll.
const POLL: Duration = Duration::from_secs(5);
/// Running ids settle before the feed changes, the web's preview delay.
const STATS_DELAY: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Section {
    #[default]
    Containers,
    Images,
    Volumes,
    Networks,
}

impl Section {
    pub(super) const ALL: [Self; 4] = [
        Self::Containers,
        Self::Images,
        Self::Volumes,
        Self::Networks,
    ];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Containers => "containers",
            Self::Images => "images",
            Self::Volumes => "volumes",
            Self::Networks => "networks",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Container,
    Image,
    Volume,
    Network,
}

impl Kind {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::Container => "container",
            Self::Image => "image",
            Self::Volume => "volume",
            Self::Network => "network",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Selection {
    pub(super) kind: Kind,
    pub(super) id: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum DetailTab {
    #[default]
    Overview,
    Logs,
    Terminal,
    Stats,
    Inspect,
    Edit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Start,
    Stop,
    Restart,
}

/// A measurement the user asked for.
#[derive(Default)]
pub(super) struct Measured<T> {
    pub(super) data: Option<T>,
    pub(super) measuring: bool,
    pub(super) error: Option<String>,
}

/// The stats pushed for running containers. Its own entity: a tick redraws only what draws them.
#[derive(Default)]
pub(super) struct Samples {
    pub(super) latest: HashMap<String, StatsSample>,
    pub(super) history: HashMap<String, VecDeque<StatsSample>>,
}

impl Samples {
    fn take(&mut self, samples: Vec<StatsSample>) {
        for sample in samples {
            let history = self.history.entry(sample.id.clone()).or_default();
            history.push_back(sample.clone());
            if history.len() > HISTORY {
                history.pop_front();
            }
            self.latest.insert(sample.id.clone(), sample);
        }
    }

    /// Forgets what is not running: a restart draws its own line.
    fn keep(&mut self, running: &[String]) -> bool {
        let before = (self.latest.len(), self.history.len());
        self.latest
            .retain(|id, _| running.binary_search(id).is_ok());
        self.history
            .retain(|id, _| running.binary_search(id).is_ok());
        before != (self.latest.len(), self.history.len())
    }
}

/// Redraws `V` when the store or the stats samples change.
pub(super) fn watch<V: 'static>(store: &Entity<Docker>, cx: &mut Context<V>) -> [Subscription; 2] {
    let samples = store.read(cx).samples.clone();
    [
        cx.observe(store, |_, _, cx| cx.notify()),
        cx.observe(&samples, |_, _, cx| cx.notify()),
    ]
}

/// How one list's read stands.
pub(super) enum Load {
    Loading,
    /// The message, and whether Retry is offered.
    Failed(String, bool),
    Ready,
}

/// A query with the subscription that redraws on its changes.
pub(super) struct Read<R: 'static> {
    query: Query<R>,
    _watch: Subscription,
}

pub(super) struct Docker {
    /// The log filter typed for each container, kept while its log view is closed.
    pub(super) log_filters: HashMap<String, String>,
    pub(super) window_key: String,
    active: bool,
    pub(super) section: Section,
    pub(super) selection: Option<Selection>,
    pub(super) tab: DetailTab,
    pub(super) show_stopped: bool,
    pub(super) collapsed: Vec<String>,
    status: Option<Read<Status>>,
    contexts: Option<Read<Vec<ContextInfo>>>,
    containers: Option<Read<Vec<Container>>>,
    images: Option<Read<Vec<Image>>>,
    volumes: Option<Read<Vec<Volume>>>,
    networks: Option<Read<Vec<Network>>>,
    detail: Option<(String, Read<ContainerDetail>)>,
    inspect: Option<((Kind, String), Read<InspectResult>)>,
    pub(super) samples: Entity<Samples>,
    /// Whether the window's frames are presented; a hidden one holds no watch and no feed.
    shown: bool,
    subscribed: Vec<String>,
    /// The feed may have been dropped on the other side: subscribe again, whatever it holds.
    resubscribe: bool,
    /// The lists still hold the previous engine's answers.
    switched: bool,
    /// A Retry is waiting for its answer.
    pub(super) retrying: AsyncAction,
    /// Counts the links that change the section, so the panel drops its search.
    pub(super) jumps: u64,
    stats_delay: Debounce<Self>,
    sizes: HashMap<String, Measured<ContainerSize>>,
    pub(super) disk: Measured<DiskUsage>,
    pub(super) edits: Edits,
    pub(super) execs: Execs,
    restore: Option<Read<RestoreState>>,
    /// The restore dialog is asked for.
    pub(super) reviewing: bool,
    edit_spec: Option<(String, Read<EditSpec>)>,
    /// The engine `disk` was read for.
    disk_scope: String,
    pub(super) busy: HashSet<String>,
    pub(super) errors: HashMap<String, String>,
    /// The state each failed action left its container in.
    failed_in: HashMap<String, String>,
    poll: Option<Interval>,
    _subscriptions: Vec<Subscription>,
}

impl Docker {
    pub(super) fn of(window_key: &str, mode: &Entity<ModeStore>, cx: &mut App) -> Entity<Self> {
        let (key, mode) = (window_key.to_owned(), mode.clone());
        PerWindow::of(window_key, cx, |cx| Self::new(key, &mode, cx))
    }

    fn new(window_key: String, mode: &Entity<ModeStore>, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let stats = hub::subscribe(w::DOCKER_STATS, cx, move |push, cx| {
            // Every window hears every push; only its own carries what this one asked for.
            let window = push.window;
            let Ok(event) = push.payload else { return };
            weak.update(cx, |this, cx| {
                if window.as_ref().is_none_or(|w| *w == this.window_key) {
                    this.sampled(event.samples, cx);
                }
            })
            .ok();
        });
        // A context switch or an engine restart drops the feed: ask for it again.
        let weak = cx.weak_entity();
        let changed = hub::subscribe(w::DOCKER_CHANGED, cx, move |_, cx| {
            weak.update(cx, Self::feed_again).ok();
        });
        let weak = cx.weak_entity();
        let engine = hub::subscribe(w::DOCKER_STATUS, cx, move |_, cx| {
            weak.update(cx, Self::feed_again).ok();
        });
        // The watch and the feed lived in the backend that was replaced.
        let weak = cx.weak_entity();
        let restarted = hub::on_resync(cx, move |cx| {
            weak.update(cx, Self::watch_again).ok();
        });
        let mode_watch = cx.observe(mode, |this, mode, cx| {
            let on = mode.read(cx).active() == "docker";
            this.set_active(on, cx);
        });
        let own = cx.observe_self(Self::sync);
        let mut this = Self {
            log_filters: HashMap::new(),
            window_key,
            active: false,
            section: Persisted::read(SECTION_KEY, cx).unwrap_or_default(),
            selection: None,
            tab: DetailTab::default(),
            show_stopped: Persisted::read(SHOW_STOPPED_KEY, cx).unwrap_or(true),
            collapsed: Persisted::read(COLLAPSED_KEY, cx).unwrap_or_default(),
            status: None,
            contexts: None,
            containers: None,
            images: None,
            volumes: None,
            networks: None,
            detail: None,
            inspect: None,
            samples: cx.new(|_| Samples::default()),
            shown: true,
            subscribed: Vec::new(),
            resubscribe: false,
            switched: false,
            retrying: AsyncAction::default(),
            jumps: 0,
            stats_delay: Debounce::new(STATS_DELAY),
            sizes: HashMap::new(),
            disk: Measured::default(),
            edits: Edits::default(),
            execs: Execs::default(),
            restore: None,
            reviewing: false,
            edit_spec: None,
            disk_scope: String::new(),
            busy: HashSet::new(),
            errors: HashMap::new(),
            failed_in: HashMap::new(),
            poll: None,
            _subscriptions: vec![stats, changed, engine, restarted, mode_watch, own],
        };
        let on = mode.read(cx).active() == "docker";
        this.set_active(on, cx);
        this
    }

    /// A window out of sight keeps what it read and hears nothing; back in sight it reads again.
    pub(super) fn set_shown(&mut self, shown: bool, cx: &mut Context<Self>) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        if !self.active {
            return;
        }
        if shown {
            self.watch_again(cx);
            client::invalidate(&Prefix::service("DockerService"), cx);
            return;
        }
        let window_key = self.window_key.clone();
        let args = (WindowArgs { window_key },);
        send(b::DOCKER_SERVICE_UNWATCH, args, cx);
        self.poll = None;
        self.stats_delay.cancel();
        if !std::mem::take(&mut self.subscribed).is_empty() {
            let window_key = self.window_key.clone();
            let args = (WindowArgs { window_key },);
            send(b::DOCKER_SERVICE_STATS_UNSUBSCRIBE, args, cx);
        }
    }

    fn watch_again(&mut self, cx: &mut Context<Self>) {
        if !self.active || !self.shown {
            return;
        }
        let args = (WindowArgs {
            window_key: self.window_key.clone(),
        },);
        send(b::DOCKER_SERVICE_WATCH, args, cx);
        self.feed_again(cx);
    }

    fn set_active(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.active == on {
            return;
        }
        self.active = on;
        let args = (WindowArgs {
            window_key: self.window_key.clone(),
        },);
        if !on {
            send(b::DOCKER_SERVICE_UNWATCH, args, cx);
        } else if self.shown {
            send(b::DOCKER_SERVICE_WATCH, args, cx);
        }
        if on {
            let args = (StatusArgs::default(),);
            self.status = read(b::DOCKER_SERVICE_STATUS, &args, cx);
            self.restore = read(b::DOCKER_SERVICE_RESTORE_STATE, &[(); 0], cx);
        } else {
            self.restore = None;
            self.drop_reads();
            self.status = None;
            self.poll = None;
            self.feed(Vec::new(), cx);
        }
        cx.notify();
    }

    fn drop_reads(&mut self) {
        self.contexts = None;
        self.containers = None;
        self.images = None;
        self.volumes = None;
        self.networks = None;
        self.detail = None;
        self.inspect = None;
        self.edit_spec = None;
    }

    pub(super) fn status<'a>(&'a self, cx: &'a App) -> Option<&'a Status> {
        self.status.as_ref()?.query.state(cx).data
    }

    /// The containers a restart stopped, while their restore is still offered.
    pub(super) fn restore_offer<'a>(&'a self, cx: &'a App) -> Option<&'a RestoreState> {
        let state = self.restore.as_ref()?.query.state(cx).data?;
        (state.state == "pending").then_some(state)
    }

    pub(super) fn review_restore(&mut self, on: bool, cx: &mut Context<Self>) {
        self.reviewing = on;
        cx.notify();
    }

    pub(super) fn ready(&self, cx: &App) -> bool {
        self.status(cx).is_some_and(|s| s.state == "ok")
    }

    /// The engine the answers belong to.
    pub(super) fn scope(&self, cx: &App) -> String {
        self.status(cx)
            .map(|s| format!("{}|{}", s.endpoint.context, s.endpoint.host))
            .unwrap_or_default()
    }

    /// Brings the reads in line with the status and the selection.
    fn sync(&mut self, cx: &mut Context<Self>) {
        if !self.active || !self.shown {
            return;
        }
        self.poll_while_down(cx);
        if !self.ready(cx) {
            self.resubscribe = true;
            if self.containers.is_some() {
                self.drop_reads();
                cx.notify();
            }
            return;
        }
        let mut changed = false;
        if self.containers.is_none() {
            let list = (ListArgs { all: true },);
            self.contexts = read(b::DOCKER_SERVICE_CONTEXTS, &[(); 0], cx);
            self.containers = read(b::DOCKER_SERVICE_CONTAINERS, &list, cx);
            self.images = read(b::DOCKER_SERVICE_IMAGES, &[(); 0], cx);
            self.volumes = read(b::DOCKER_SERVICE_VOLUMES, &[(); 0], cx);
            self.networks = read(b::DOCKER_SERVICE_NETWORKS, &[(); 0], cx);
            changed = true;
        }
        let refreshing = self
            .containers
            .as_ref()
            .is_some_and(|r| r.query.state(cx).refreshing);
        if self.switched && !refreshing {
            self.switched = false;
            changed = true;
        }
        let scope = self.scope(cx);
        if self.disk_scope != scope {
            self.switched = !self.disk_scope.is_empty();
            let stored: HashMap<String, DiskUsage> =
                Persisted::read(DISK_KEY, cx).unwrap_or_default();
            self.disk = Measured {
                data: stored.get(&scope).cloned(),
                ..Measured::default()
            };
            self.disk_scope = scope;
            changed = true;
        }
        changed |= self.sync_selection(cx);
        changed |= self.sync_edit(cx);
        changed |= self.sync_errors(cx);
        self.sync_stats(cx);
        if changed {
            cx.notify();
        }
    }

    fn sync_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let selected = self.selection.clone();
        let container = selected
            .as_ref()
            .filter(|s| s.kind == Kind::Container)
            .map(|s| s.id.clone());
        let resource = selected
            .filter(|s| s.kind != Kind::Container)
            .map(|s| (s.kind, s.id));
        let mut changed = false;
        if self.detail.as_ref().map(|d| &d.0) != container.as_ref() {
            self.detail = container.and_then(|id| {
                let args = (IdArgs { id: id.clone() },);
                read(b::DOCKER_SERVICE_INSPECT_CONTAINER, &args, cx).map(|q| (id, q))
            });
            changed = true;
        }
        if self.inspect.as_ref().map(|i| &i.0) != resource.as_ref() {
            self.inspect = resource.and_then(|(kind, id)| {
                let args = (InspectArgs {
                    kind: kind.key().to_owned(),
                    id: id.clone(),
                },);
                read(b::DOCKER_SERVICE_INSPECT, &args, cx).map(|q| ((kind, id), q))
            });
            changed = true;
        }
        changed
    }

    /// Keeps the draft of the container on the Edit tab in step with what the engine says.
    fn sync_edit(&mut self, cx: &mut Context<Self>) -> bool {
        let wanted = self
            .selection
            .as_ref()
            .filter(|s| s.kind == Kind::Container && self.tab == DetailTab::Edit)
            .map(|s| s.id.clone());
        let mut changed = false;
        if self.edit_spec.as_ref().map(|e| &e.0) != wanted.as_ref() {
            self.edit_spec = wanted.and_then(|id| {
                let args = (IdArgs { id: id.clone() },);
                read(b::DOCKER_SERVICE_CONTAINER_EDIT_SPEC, &args, cx).map(|q| (id, q))
            });
            changed = true;
        }
        let spec = self
            .edit_spec
            .as_ref()
            .and_then(|(id, r)| r.query.state(cx).data.filter(|s| &s.id == id).cloned());
        if let Some(spec) = spec {
            changed |= self.edits.ensure(spec);
        }
        changed
    }

    pub(super) fn keep_edit_spec(&mut self, id: &str, spec: EditSpec, cx: &mut Context<Self>) {
        let args = (IdArgs { id: id.to_owned() },);
        if let Ok(key) = Key::new(b::DOCKER_SERVICE_CONTAINER_EDIT_SPEC, &args) {
            client::set(&key, spec, cx);
        }
    }

    pub(super) fn detail(&self) -> Option<&Query<ContainerDetail>> {
        self.detail.as_ref().map(|d| &d.1.query)
    }

    pub(super) fn inspect(&self) -> Option<&Query<InspectResult>> {
        self.inspect.as_ref().map(|i| &i.1.query)
    }

    fn poll_while_down(&mut self, cx: &mut Context<Self>) {
        let down = self.status.as_ref().is_some_and(|r| {
            let state = r.query.state(cx);
            state.error.is_some() || state.data.is_some_and(|s| s.state != "ok")
        });
        if !down {
            self.poll = None;
        } else if self.poll.is_none() {
            self.poll = Some(Interval::new(POLL, cx, |_, cx| {
                client::invalidate(&Prefix::named("DockerService.Status"), cx);
            }));
        }
    }

    pub(super) fn containers<'a>(&'a self, cx: &'a App) -> &'a [Container] {
        data(self.containers.as_ref(), cx)
    }

    pub(super) fn images<'a>(&'a self, cx: &'a App) -> &'a [Image] {
        data(self.images.as_ref(), cx)
    }

    pub(super) fn volumes<'a>(&'a self, cx: &'a App) -> &'a [Volume] {
        data(self.volumes.as_ref(), cx)
    }

    pub(super) fn networks<'a>(&'a self, cx: &'a App) -> &'a [Network] {
        data(self.networks.as_ref(), cx)
    }

    pub(super) fn contexts<'a>(&'a self, cx: &'a App) -> &'a [ContextInfo] {
        data(self.contexts.as_ref(), cx)
    }

    pub(super) fn select(
        &mut self,
        selection: Option<Selection>,
        tab: DetailTab,
        cx: &mut Context<Self>,
    ) {
        self.selection = selection;
        self.tab = tab;
        cx.notify();
    }

    /// Drops an action's error once its container has moved on by other means.
    fn sync_errors(&mut self, cx: &App) -> bool {
        let moved: Vec<String> = self
            .failed_in
            .iter()
            .filter(|(id, state)| {
                self.containers(cx)
                    .iter()
                    .find(|c| &c.id == *id)
                    .is_none_or(|c| c.state != **state)
            })
            .map(|(id, _)| id.clone())
            .collect();
        for id in &moved {
            self.failed_in.remove(id);
            self.errors.remove(id);
        }
        !moved.is_empty()
    }

    fn state_of(&self, id: &str, cx: &App) -> String {
        self.containers(cx)
            .iter()
            .find(|c| c.id == id)
            .map(|c| c.state.clone())
            .unwrap_or_default()
    }

    pub(super) fn load(&self, section: Section, cx: &App) -> Load {
        let switched = self.switched;
        match section {
            Section::Containers => load(self.containers.as_ref(), switched, cx),
            Section::Images => load(self.images.as_ref(), switched, cx),
            Section::Volumes => load(self.volumes.as_ref(), switched, cx),
            Section::Networks => load(self.networks.as_ref(), switched, cx),
        }
    }

    /// Whether the containers are being read again.
    pub(super) fn refreshing(&self, cx: &App) -> bool {
        self.containers
            .as_ref()
            .is_some_and(|r| r.query.state(cx).refreshing)
    }

    /// A link to another list: the panel drops its search with it.
    pub(super) fn jump(&mut self, section: Section, cx: &mut Context<Self>) {
        self.jumps += 1;
        self.set_section(section, cx);
    }

    pub(super) fn open_container(&mut self, id: &str, tab: DetailTab, cx: &mut Context<Self>) {
        let selection = Selection {
            kind: Kind::Container,
            id: id.to_owned(),
        };
        self.select(Some(selection), tab, cx);
    }

    pub(super) fn set_tab(&mut self, tab: DetailTab, cx: &mut Context<Self>) {
        self.tab = tab;
        cx.notify();
    }

    pub(super) fn set_section(&mut self, section: Section, cx: &mut Context<Self>) {
        self.section = section;
        Persisted::write(SECTION_KEY, &section, cx).ok();
        cx.notify();
    }

    pub(super) fn set_show_stopped(&mut self, on: bool, cx: &mut Context<Self>) {
        self.show_stopped = on;
        Persisted::write(SHOW_STOPPED_KEY, &on, cx).ok();
        cx.notify();
    }

    pub(super) fn toggle_project(&mut self, name: &str, cx: &mut Context<Self>) {
        match self.collapsed.iter().position(|n| n == name) {
            Some(at) => {
                self.collapsed.remove(at);
            }
            None => self.collapsed.push(name.to_owned()),
        }
        Persisted::write(COLLAPSED_KEY, &self.collapsed, cx).ok();
        cx.notify();
    }

    /// Re-reads everything the engine reports.
    pub(super) fn reread(cx: &App) {
        client::invalidate(&Prefix::service("DockerService"), cx);
    }

    pub(super) fn retry(&mut self, cx: &mut Context<Self>) {
        let call = client::call(
            b::DOCKER_SERVICE_STATUS,
            (StatusArgs { refresh: true },),
            cx,
        );
        let landed = Self::take_status(false, None);
        self.retrying.run(
            cx,
            |this: &mut Self| &mut this.retrying,
            |cx| held(cx, call.wait(), landed),
            |_, _, _| {},
        );
    }

    pub(super) fn use_context(&mut self, name: String, window: WindowId, cx: &mut Context<Self>) {
        let call = client::call(
            b::DOCKER_SERVICE_USE_CONTEXT,
            (UseContextArgs { name },),
            cx,
        );
        self.resubscribe = true;
        let landed = Self::take_status(true, Some(window));
        cx.spawn(async move |_, cx| {
            let result = call.wait().await;
            cx.update(|cx| landed(&result, cx));
        })
        .detach();
    }

    /// Caches the status a call answered with; re-reads the rest when asked, or when it failed.
    /// A failure is said in `failed`'s window, when given one.
    fn take_status(
        reread: bool,
        failed: Option<WindowId>,
    ) -> impl FnOnce(&Result<Status, CallError>, &mut App) {
        move |result, cx| {
            if let (Some(window), Err(error)) = (failed, result) {
                toast_error(window, error_text(error), cx);
            }
            let key = Key::new(b::DOCKER_SERVICE_STATUS, &(StatusArgs::default(),));
            let taken = match (result, key) {
                (Ok(status), Ok(key)) => {
                    client::set(&key, status.clone(), cx);
                    true
                }
                _ => false,
            };
            if reread || !taken {
                Self::reread(cx);
            }
        }
    }

    /// Runs `action` on each of `ids` not already busy.
    pub(super) fn act(&mut self, action: Action, ids: Vec<String>, cx: &mut Context<Self>) {
        for id in ids {
            if !self.busy.insert(id.clone()) {
                continue;
            }
            self.errors.remove(&id);
            self.failed_in.remove(&id);
            let method = match action {
                Action::Start => b::DOCKER_SERVICE_START,
                Action::Stop => b::DOCKER_SERVICE_STOP,
                Action::Restart => b::DOCKER_SERVICE_RESTART,
            };
            let call = client::call(method, (IdArgs { id: id.clone() },), cx);
            cx.spawn(async move |this, cx| {
                let result = call.wait().await;
                this.update(cx, |this, cx| {
                    this.busy.remove(&id);
                    if let Err(error) = result {
                        let state = this.state_of(&id, cx);
                        this.failed_in.insert(id.clone(), state);
                        this.errors.insert(id, error_text(&error));
                    }
                    Self::reread(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
        cx.notify();
    }

    pub(super) fn size(&self, id: &str, cx: &App) -> Option<&Measured<ContainerSize>> {
        self.sizes.get(&format!("{}\n{id}", self.scope(cx)))
    }

    pub(super) fn measure_size(&mut self, id: &str, cx: &mut Context<Self>) {
        let key = format!("{}\n{id}", self.scope(cx));
        let entry = self.sizes.entry(key.clone()).or_default();
        if entry.measuring {
            return;
        }
        entry.measuring = true;
        entry.error = None;
        let args = (IdArgs { id: id.to_owned() },);
        let call = client::call(b::DOCKER_SERVICE_CONTAINER_SIZE, args, cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                let entry = this.sizes.entry(key).or_default();
                entry.measuring = false;
                match result {
                    Ok(size) => entry.data = Some(size),
                    Err(error) => entry.error = Some(error_text(&error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    pub(super) fn measure_disk(&mut self, cx: &mut Context<Self>) {
        if self.disk.measuring {
            return;
        }
        self.disk.measuring = true;
        self.disk.error = None;
        let scope = self.disk_scope.clone();
        let call = client::call(b::DOCKER_SERVICE_DISK_USAGE, [(); 0], cx);
        cx.spawn(async move |this, cx| {
            let result = call.wait().await;
            this.update(cx, |this, cx| {
                if let Ok(usage) = &result {
                    store_disk(&scope, usage.clone(), cx);
                }
                if this.disk_scope == scope {
                    this.disk.measuring = false;
                    match result {
                        Ok(usage) => this.disk.data = Some(usage),
                        Err(error) => this.disk.error = Some(error_text(&error)),
                    }
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn feed_again(&mut self, cx: &mut Context<Self>) {
        self.resubscribe = true;
        cx.notify();
    }

    fn sync_stats(&mut self, cx: &mut Context<Self>) {
        let mut ids: Vec<String> = self
            .containers(cx)
            .iter()
            .filter(|c| c.state == "running")
            .map(|c| c.id.clone())
            .collect();
        ids.sort();
        // A list still loading says nothing about what runs.
        if matches!(self.load(Section::Containers, cx), Load::Ready) {
            self.samples.clone().update(cx, |samples, cx| {
                if samples.keep(&ids) {
                    cx.notify();
                }
            });
        }
        if ids != self.subscribed || (self.resubscribe && !ids.is_empty()) {
            self.stats_delay
                .call(cx, move |this, cx| this.feed(ids, cx));
        } else {
            self.stats_delay.cancel();
        }
    }

    fn feed(&mut self, ids: Vec<String>, cx: &mut Context<Self>) {
        self.stats_delay.cancel();
        if ids == self.subscribed && !self.resubscribe {
            return;
        }
        self.resubscribe = false;
        self.subscribed.clone_from(&ids);
        let window_key = self.window_key.clone();
        if ids.is_empty() {
            self.samples.update(cx, |samples, cx| {
                *samples = Samples::default();
                cx.notify();
            });
            let args = (WindowArgs { window_key },);
            send(b::DOCKER_SERVICE_STATS_UNSUBSCRIBE, args, cx);
        } else {
            let args = (StatsArgs { window_key, ids },);
            send(b::DOCKER_SERVICE_STATS_SUBSCRIBE, args, cx);
        }
        cx.notify();
    }

    fn sampled(&mut self, samples: Vec<StatsSample>, cx: &mut Context<Self>) {
        if !self.active || !self.shown {
            return;
        }
        self.samples.update(cx, |held, cx| {
            held.take(samples);
            cx.notify();
        });
    }
}

fn load<T>(read: Option<&Read<Vec<T>>>, switched: bool, cx: &App) -> Load
where
    T: serde::de::DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    let Some(read) = read else {
        return Load::Loading;
    };
    let state = read.query.state(cx);
    if switched && state.refreshing {
        return Load::Loading;
    }
    match (state.error, state.data) {
        (Some(error), None) => Load::Failed(error_text(error), is_retryable(error)),
        (Some(error), Some(_)) if switched => Load::Failed(error_text(error), is_retryable(error)),
        (_, None) => Load::Loading,
        _ => Load::Ready,
    }
}

fn data<'a, T>(read: Option<&'a Read<Vec<T>>>, cx: &'a App) -> &'a [T]
where
    T: serde::de::DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    read.and_then(|r| r.query.state(cx).data)
        .map_or(&[], Vec::as_slice)
}

fn read<A, R>(
    method: kira_wire::Method<A, R>,
    args: &A,
    cx: &mut Context<Docker>,
) -> Option<Read<R>>
where
    A: Serialize + 'static,
    R: serde::de::DeserializeOwned + PartialEq + Send + Sync + 'static,
{
    let key = Key::new(method, args).ok()?;
    let query = Query::new(&key, Keep::Idle, cx);
    let _watch = query.observe(cx);
    Some(Read { query, _watch })
}

/// Keeps `usage` for `scope` across runs, the newest engines only.
fn store_disk(scope: &str, usage: DiskUsage, cx: &App) {
    let mut stored: HashMap<String, DiskUsage> = Persisted::read(DISK_KEY, cx).unwrap_or_default();
    stored.insert(scope.to_owned(), usage);
    while stored.len() > DISK_SCOPES {
        // RFC 3339 in one zone sorts by time.
        let oldest = stored
            .iter()
            .min_by(|a, b| a.1.taken_at.cmp(&b.1.taken_at))
            .map(|(k, _)| k.clone());
        let Some(oldest) = oldest else { break };
        stored.remove(&oldest);
    }
    Persisted::write(DISK_KEY, &stored, cx).ok();
}

/// Sends a call nobody waits for: dropping it would cancel it.
pub(super) fn send<A, R>(method: Method<A, R>, args: A, cx: &mut App)
where
    A: Serialize,
    R: DeserializeOwned + 'static,
{
    let call = client::call(method, args, cx);
    fire(call, "docker", "a docker call failed", cx);
}
