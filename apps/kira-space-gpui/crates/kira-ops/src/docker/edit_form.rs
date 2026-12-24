//! The text controls of the edit form: what each shows of a draft, what typing in it changes, and
//! the input states kept between renders.

use std::collections::HashMap;

use gpui::{AppContext as _, Context, Entity, EventEmitter, SharedString, Subscription, Window};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use kira_wire::docker::{EditMount, PortBinding, RestartPolicy};

use super::edit_diff::{MIB, Res};
use super::edit_store::Draft;
use super::edit_view::EditView;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum FieldId {
    Name,
    Retries,
    Cpus,
    Number(&'static str),
    CpuSet(&'static str),
    Size(&'static str),
    Aliases(String),
    Image,
    User,
    Hostname,
    Entrypoint,
    Cmd,
    EnvKey(usize),
    EnvValue(usize),
    LabelKey(usize),
    LabelValue(usize),
    PortContainer(usize),
    PortIp(usize),
    PortHost(usize),
    MountSource(usize),
    MountTarget(usize),
    CapAdd(usize),
    CapDrop(usize),
}

pub(super) fn res_of(key: &str) -> Res {
    Res::ALL
        .into_iter()
        .find(|r| r.key() == key)
        .unwrap_or(Res::Memory)
}

pub(super) fn to_number(text: &str) -> f64 {
    text.trim()
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .unwrap_or(0.0)
}

fn split_entry(entry: &str) -> (&str, &str) {
    entry.split_once('=').unwrap_or((entry, ""))
}

fn lines(text: &str) -> Vec<String> {
    if text.is_empty() {
        Vec::new()
    } else {
        text.split('\n').map(str::to_owned).collect()
    }
}

impl FieldId {
    /// What the control shows. `gib` is the unit of a size field.
    pub(super) fn text(&self, draft: &Draft, gib: bool) -> String {
        let ip = &draft.in_place;
        let rc = &draft.recreate;
        let positive = |n: i64| if n == 0 { String::new() } else { n.to_string() };
        let at = |list: &[String], i: usize| list.get(i).cloned().unwrap_or_default();
        let port = |i: usize| {
            rc.ports
                .get(i)
                .cloned()
                .unwrap_or_else(PortBinding::default)
        };
        let mount = |i: usize| rc.mounts.get(i).cloned().unwrap_or_else(EditMount::default);
        match self {
            Self::Name => ip.name.clone(),
            Self::Retries => ip.restart.max_retries.to_string(),
            Self::Cpus => match ip.resources.nano_cpus {
                n if n > 0 => (n as f64 / 1e9).to_string(),
                _ => String::new(),
            },
            Self::Number(key) => {
                let mut r = ip.resources.clone();
                let value = res_of(key).number_mut(&mut r).map_or(0, |n| *n);
                // The quota pair always shows its number, the rest hide an unset one.
                if matches!(*key, "cpuQuota" | "cpuPeriod") {
                    value.to_string()
                } else {
                    positive(value)
                }
            }
            Self::CpuSet(key) => {
                let mut r = ip.resources.clone();
                res_of(key)
                    .text_mut(&mut r)
                    .map_or_else(String::new, |s| s.clone())
            }
            Self::Size(key) => {
                let mut r = ip.resources.clone();
                match res_of(key).number_mut(&mut r).map_or(0, |n| *n) {
                    n if n > 0 => {
                        let factor = if gib { MIB * 1024 } else { MIB };
                        (n as f64 / factor as f64).to_string()
                    }
                    _ => String::new(),
                }
            }
            Self::Aliases(name) => ip
                .networks
                .iter()
                .find(|n| &n.name == name)
                .map_or_else(String::new, |n| n.aliases.join(", ")),
            Self::Image => rc.image.clone(),
            Self::User => rc.user.clone(),
            Self::Hostname => rc.hostname.clone(),
            Self::Entrypoint => rc.entrypoint.join("\n"),
            Self::Cmd => rc.cmd.join("\n"),
            Self::EnvKey(i) => split_entry(&at(&rc.env, *i)).0.to_owned(),
            Self::EnvValue(i) => split_entry(&at(&rc.env, *i)).1.to_owned(),
            Self::LabelKey(i) => draft
                .labels
                .get(*i)
                .map_or_else(String::new, |l| l.0.clone()),
            Self::LabelValue(i) => draft
                .labels
                .get(*i)
                .map_or_else(String::new, |l| l.1.clone()),
            Self::PortContainer(i) => port(*i).container_port.to_string(),
            Self::PortIp(i) => port(*i).host_ip,
            Self::PortHost(i) => port(*i).host_port,
            Self::MountSource(i) => mount(*i).source,
            Self::MountTarget(i) => mount(*i).target,
            Self::CapAdd(i) => at(&rc.cap_add, *i),
            Self::CapDrop(i) => at(&rc.cap_drop, *i),
        }
    }

    /// Puts what was typed into the draft.
    pub(super) fn set(&self, draft: &mut Draft, gib: bool, text: &str) {
        let ip = &mut draft.in_place;
        let rc = &mut draft.recreate;
        match self {
            Self::Name => text.clone_into(&mut ip.name),
            Self::Retries => {
                ip.restart = RestartPolicy {
                    name: ip.restart.name.clone(),
                    max_retries: to_number(text) as i64,
                };
            }
            Self::Cpus => {
                let n = to_number(text);
                ip.resources.nano_cpus = if n > 0.0 { (n * 1e9).round() as i64 } else { 0 };
            }
            Self::Number(key) => {
                if let Some(slot) = res_of(key).number_mut(&mut ip.resources) {
                    *slot = to_number(text) as i64;
                }
            }
            Self::CpuSet(key) => {
                if let Some(slot) = res_of(key).text_mut(&mut ip.resources) {
                    text.clone_into(slot);
                }
            }
            Self::Size(key) => {
                let factor = (if gib { MIB * 1024 } else { MIB }) as f64;
                let n = to_number(text);
                if let Some(slot) = res_of(key).number_mut(&mut ip.resources) {
                    *slot = if n > 0.0 {
                        (n * factor).round() as i64
                    } else {
                        0
                    };
                }
            }
            Self::Aliases(name) => {
                if let Some(network) = ip.networks.iter_mut().find(|n| &n.name == name) {
                    network.aliases = text
                        .split(',')
                        .map(str::trim)
                        .filter(|a| !a.is_empty())
                        .map(str::to_owned)
                        .collect();
                }
            }
            Self::Image => text.clone_into(&mut rc.image),
            Self::User => text.clone_into(&mut rc.user),
            Self::Hostname => text.clone_into(&mut rc.hostname),
            Self::Entrypoint => rc.entrypoint = lines(text),
            Self::Cmd => rc.cmd = lines(text),
            Self::EnvKey(i) | Self::EnvValue(i) => {
                if let Some(entry) = rc.env.get_mut(*i) {
                    let (key, value) = split_entry(entry);
                    *entry = if matches!(self, Self::EnvKey(_)) {
                        format!("{text}={value}")
                    } else {
                        format!("{key}={text}")
                    };
                }
            }
            Self::LabelKey(i) | Self::LabelValue(i) => {
                if let Some(label) = draft.labels.get_mut(*i) {
                    let slot = if matches!(self, Self::LabelKey(_)) {
                        &mut label.0
                    } else {
                        &mut label.1
                    };
                    text.clone_into(slot);
                }
                draft.collect_labels();
            }
            Self::PortContainer(i) => {
                if let Some(port) = rc.ports.get_mut(*i) {
                    port.container_port = to_number(text) as i64;
                }
            }
            Self::PortIp(i) => {
                if let Some(port) = rc.ports.get_mut(*i) {
                    text.clone_into(&mut port.host_ip);
                }
            }
            Self::PortHost(i) => {
                if let Some(port) = rc.ports.get_mut(*i) {
                    text.clone_into(&mut port.host_port);
                }
            }
            Self::MountSource(i) => {
                if let Some(mount) = rc.mounts.get_mut(*i) {
                    text.clone_into(&mut mount.source);
                }
            }
            Self::MountTarget(i) => {
                if let Some(mount) = rc.mounts.get_mut(*i) {
                    text.clone_into(&mut mount.target);
                }
            }
            Self::CapAdd(i) => {
                if let Some(cap) = rc.cap_add.get_mut(*i) {
                    text.clone_into(cap);
                }
            }
            Self::CapDrop(i) => {
                if let Some(cap) = rc.cap_drop.get_mut(*i) {
                    text.clone_into(cap);
                }
            }
        }
    }

    pub(super) fn is_multiline(&self) -> bool {
        matches!(self, Self::Entrypoint | Self::Cmd)
    }
}

enum Control {
    Line(Entity<InputState>),
    Area(Entity<TextareaState>),
}

struct Cell {
    control: Control,
    /// The draft's text as last written to or read from the control.
    seen: String,
    _subscription: Subscription,
}

impl Cell {
    fn new(
        id: &FieldId,
        value: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<EditView>,
    ) -> Self {
        let field = id.clone();
        let (control, subscription) = if id.is_multiline() {
            let state = cx.new(|cx| TextareaState::new(window, cx));
            state.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            let sub = typing(&state, field, |s| s.value().to_string(), cx);
            (Control::Area(state), sub)
        } else {
            let placeholder: SharedString = placeholder.to_owned().into();
            let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
            state.update(cx, |s, cx| s.set_value(value.clone(), window, cx));
            let sub = typing(&state, field, |s| s.value().to_string(), cx);
            (Control::Line(state), sub)
        };
        Self {
            control,
            seen: value,
            _subscription: subscription,
        }
    }
}

/// Hands what is typed into `state` to the draft.
fn typing<S: EventEmitter<InputEvent> + 'static>(
    state: &Entity<S>,
    field: FieldId,
    value: fn(&S) -> String,
    cx: &mut Context<EditView>,
) -> Subscription {
    cx.subscribe(state, move |this, state, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            let typed = value(state.read(cx));
            this.typed(&field, &typed, cx);
        }
    })
}

/// The input state of every field on show, following the draft when it changes elsewhere.
#[derive(Default)]
pub(super) struct Inputs {
    cells: HashMap<FieldId, Cell>,
}

impl Inputs {
    fn cell(
        &mut self,
        id: &FieldId,
        value: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<EditView>,
    ) -> &Control {
        let cell = self
            .cells
            .entry(id.clone())
            .or_insert_with(|| Cell::new(id, value.clone(), placeholder, window, cx));
        if cell.seen != value {
            cell.seen.clone_from(&value);
            match &cell.control {
                Control::Line(state) => {
                    state.update(cx, |s, cx| s.set_value(value, window, cx));
                }
                Control::Area(state) => {
                    state.update(cx, |s, cx| s.set_value(value, window, cx));
                }
            }
        }
        &cell.control
    }

    pub(super) fn line(
        &mut self,
        id: &FieldId,
        value: String,
        placeholder: &str,
        window: &mut Window,
        cx: &mut Context<EditView>,
    ) -> Option<Entity<InputState>> {
        match self.cell(id, value, placeholder, window, cx) {
            Control::Line(state) => Some(state.clone()),
            Control::Area(_) => None,
        }
    }

    pub(super) fn area(
        &mut self,
        id: &FieldId,
        value: String,
        window: &mut Window,
        cx: &mut Context<EditView>,
    ) -> Option<Entity<TextareaState>> {
        match self.cell(id, value, "", window, cx) {
            Control::Area(state) => Some(state.clone()),
            Control::Line(_) => None,
        }
    }

    /// Records that the draft now holds what the control of `id` shows.
    pub(super) fn took(&mut self, id: &FieldId, text: String) {
        if let Some(cell) = self.cells.get_mut(id) {
            cell.seen = text;
        }
    }
}
