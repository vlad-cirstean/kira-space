//! What a container edit would change and what is wrong with it. Field paths and rules mirror the
//! backend, which stays the authority.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use gpui::App;
use kira_core::text::t;
use kira_i18n::format::bytes;
use kira_i18n::messages::catalog::{common, docker};
use kira_wire::docker::{
    EditMount, EditNetwork, InPlaceSpec, PortBinding, RecreateSpec, Resources, RestartPolicy,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

pub(super) const MIB: i64 = 1024 * 1024;
const MIN_MEMORY: i64 = 6 * MIB;

/// Whether the engine takes a change as it runs, or needs a new container.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Now,
    Recreate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Section {
    InPlace,
    Recreate,
}

#[derive(Clone, Debug)]
pub(super) struct Change {
    pub(super) section: Section,
    pub(super) field: String,
    pub(super) label: String,
    pub(super) from: String,
    pub(super) to: String,
    pub(super) mode: Mode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Res {
    CpuShares,
    NanoCpus,
    CpuQuota,
    CpuPeriod,
    CpusetCpus,
    CpusetMems,
    Memory,
    MemorySwap,
    MemoryReservation,
    BlkioWeight,
    PidsLimit,
}

#[derive(PartialEq, Eq)]
enum ResValue<'a> {
    Number(i64),
    Text(&'a str),
}

impl ResValue<'_> {
    fn is_unset(&self) -> bool {
        matches!(self, Self::Number(0) | Self::Text(""))
    }
}

impl Res {
    pub(super) const ALL: [Self; 11] = [
        Self::CpuShares,
        Self::NanoCpus,
        Self::CpuQuota,
        Self::CpuPeriod,
        Self::CpusetCpus,
        Self::CpusetMems,
        Self::Memory,
        Self::MemorySwap,
        Self::MemoryReservation,
        Self::BlkioWeight,
        Self::PidsLimit,
    ];

    pub(super) fn key(self) -> &'static str {
        match self {
            Self::CpuShares => "cpuShares",
            Self::NanoCpus => "nanoCpus",
            Self::CpuQuota => "cpuQuota",
            Self::CpuPeriod => "cpuPeriod",
            Self::CpusetCpus => "cpusetCpus",
            Self::CpusetMems => "cpusetMems",
            Self::Memory => "memory",
            Self::MemorySwap => "memorySwap",
            Self::MemoryReservation => "memoryReservation",
            Self::BlkioWeight => "blkioWeight",
            Self::PidsLimit => "pidsLimit",
        }
    }

    pub(super) fn label(self, cx: &App) -> String {
        let message = match self {
            Self::CpuShares => docker::EDIT_CPU_SHARES_LABEL,
            Self::NanoCpus => docker::EDIT_CPUS_LABEL,
            Self::CpuQuota => docker::EDIT_CPU_QUOTA_LABEL,
            Self::CpuPeriod => docker::EDIT_CPU_PERIOD_LABEL,
            Self::CpusetCpus => docker::EDIT_CPUSET_LABEL,
            Self::CpusetMems => docker::EDIT_CPUSET_MEMS_LABEL,
            Self::Memory => common::METRIC_MEMORY_LABEL,
            Self::MemorySwap => docker::EDIT_SWAP_LABEL,
            Self::MemoryReservation => docker::EDIT_MEMORY_RESERVATION_LABEL,
            Self::BlkioWeight => docker::EDIT_BLKIO_LABEL,
            Self::PidsLimit => docker::EDIT_PIDS_LABEL,
        };
        t(cx, message, &[])
    }

    fn value(self, r: &Resources) -> ResValue<'_> {
        use ResValue::{Number, Text};
        match self {
            Self::CpuShares => Number(r.cpu_shares),
            Self::NanoCpus => Number(r.nano_cpus),
            Self::CpuQuota => Number(r.cpu_quota),
            Self::CpuPeriod => Number(r.cpu_period),
            Self::CpusetCpus => Text(&r.cpuset_cpus),
            Self::CpusetMems => Text(&r.cpuset_mems),
            Self::Memory => Number(r.memory),
            Self::MemorySwap => Number(r.memory_swap),
            Self::MemoryReservation => Number(r.memory_reservation),
            Self::BlkioWeight => Number(r.blkio_weight),
            Self::PidsLimit => Number(r.pids_limit),
        }
    }

    pub(super) fn number_mut(self, r: &mut Resources) -> Option<&mut i64> {
        match self {
            Self::CpuShares => Some(&mut r.cpu_shares),
            Self::NanoCpus => Some(&mut r.nano_cpus),
            Self::CpuQuota => Some(&mut r.cpu_quota),
            Self::CpuPeriod => Some(&mut r.cpu_period),
            Self::CpusetCpus | Self::CpusetMems => None,
            Self::Memory => Some(&mut r.memory),
            Self::MemorySwap => Some(&mut r.memory_swap),
            Self::MemoryReservation => Some(&mut r.memory_reservation),
            Self::BlkioWeight => Some(&mut r.blkio_weight),
            Self::PidsLimit => Some(&mut r.pids_limit),
        }
    }

    pub(super) fn text_mut(self, r: &mut Resources) -> Option<&mut String> {
        match self {
            Self::CpusetCpus => Some(&mut r.cpuset_cpus),
            Self::CpusetMems => Some(&mut r.cpuset_mems),
            _ => None,
        }
    }

    pub(super) fn changed(self, base: &Resources, draft: &Resources) -> bool {
        self.value(base) != self.value(draft)
    }

    /// Whether the engine can apply this field's change in place.
    pub(super) fn mode(self, base: &Resources, draft: &Resources) -> Mode {
        let recreate = match self {
            Self::PidsLimit => false,
            Self::NanoCpus | Self::CpuQuota | Self::CpuPeriod => {
                let cleared = draft.nano_cpus == 0 && !has_quota(draft);
                let switched = (base.nano_cpus != 0 && has_quota(draft))
                    || (has_quota(base) && draft.nano_cpus != 0);
                let had = base.nano_cpus != 0 || has_quota(base);
                switched || (had && cleared)
            }
            _ => !self.value(base).is_unset() && self.value(draft).is_unset(),
        };
        if recreate { Mode::Recreate } else { Mode::Now }
    }

    fn show(self, r: &Resources, cx: &App) -> String {
        match self.value(r) {
            v if v.is_unset() => t(
                cx,
                if self == Self::MemorySwap {
                    docker::EDIT_ENGINE_DEFAULT_STATUS
                } else {
                    common::STATE_NONE_OPTION
                },
                &[],
            ),
            ResValue::Text(text) => text.to_owned(),
            ResValue::Number(-1) if self == Self::MemorySwap => {
                t(cx, docker::EDIT_UNLIMITED_LABEL, &[])
            }
            ResValue::Number(n)
                if matches!(
                    self,
                    Self::Memory | Self::MemorySwap | Self::MemoryReservation
                ) =>
            {
                bytes(n as f64)
            }
            ResValue::Number(n) if self == Self::NanoCpus => (n as f64 / 1e9).to_string(),
            ResValue::Number(n) => n.to_string(),
        }
    }
}

pub(super) fn has_quota(r: &Resources) -> bool {
    r.cpu_quota != 0 || r.cpu_period != 0
}

/// Three-way merge of plain JSON: a field the draft left alone takes the new base, an edited one
/// keeps the draft; arrays are leaves.
fn merge_values(old: &Value, draft: &Value, new: &Value) -> Value {
    if draft == old {
        return new.clone();
    }
    match (draft, old.as_object(), new.as_object()) {
        (Value::Object(draft), Some(old), Some(new)) => Value::Object(
            draft
                .iter()
                .map(|(key, value)| {
                    let null = Value::Null;
                    let merged = merge_values(
                        old.get(key).unwrap_or(&null),
                        value,
                        new.get(key).unwrap_or(&null),
                    );
                    (key.clone(), merged)
                })
                .collect(),
        ),
        _ => draft.clone(),
    }
}

/// `draft` rebased from `old` onto `new`; the draft itself where the values do not round-trip.
pub(super) fn merge3<T: Serialize + DeserializeOwned + Clone>(old: &T, draft: &T, new: &T) -> T {
    let merged = (|| {
        let (old, draft, new) = (
            serde_json::to_value(old)?,
            serde_json::to_value(draft)?,
            serde_json::to_value(new)?,
        );
        serde_json::from_value(merge_values(&old, &draft, &new))
    })();
    merged.unwrap_or_else(|_: serde_json::Error| draft.clone())
}

fn restart_text(r: &RestartPolicy) -> String {
    if r.name == "on-failure" && r.max_retries > 0 {
        format!("{}:{}", r.name, r.max_retries)
    } else {
        r.name.clone()
    }
}

fn change(section: Section, field: String, label: String, from: String, to: String) -> Change {
    let mode = match section {
        Section::InPlace => Mode::Now,
        Section::Recreate => Mode::Recreate,
    };
    Change {
        section,
        field,
        label,
        from,
        to,
        mode,
    }
}

fn network_changes(base: &[EditNetwork], draft: &[EditNetwork], out: &mut Vec<Change>, cx: &App) {
    let text = |n: Option<&EditNetwork>| match n {
        Some(n) if !n.aliases.is_empty() => n.aliases.join(", "),
        Some(_) => t(cx, docker::EDIT_ATTACHED_STATUS, &[]),
        None => t(cx, docker::EDIT_DETACHED_STATUS, &[]),
    };
    let mut seen = HashSet::new();
    for n in base.iter().chain(draft) {
        if !seen.insert(n.name.as_str()) {
            continue;
        }
        let from = base.iter().find(|x| x.name == n.name);
        let to = draft.iter().find(|x| x.name == n.name);
        if from.map(|x| &x.aliases) != to.map(|x| &x.aliases) {
            out.push(change(
                Section::InPlace,
                format!("networks.{}", n.name),
                t(
                    cx,
                    docker::EDIT_NETWORK_LABEL,
                    &[("name", n.name.clone().into())],
                ),
                text(from),
                text(to),
            ));
        }
    }
}

fn in_place_changes(base: &InPlaceSpec, draft: &InPlaceSpec, out: &mut Vec<Change>, cx: &App) {
    if base.name != draft.name {
        out.push(change(
            Section::InPlace,
            "name".to_owned(),
            t(cx, common::FIELD_NAME_LABEL, &[]),
            base.name.clone(),
            draft.name.clone(),
        ));
    }
    let (b, d) = (&base.resources, &draft.resources);
    for res in Res::ALL {
        if res.changed(b, d) {
            let mut row = change(
                Section::InPlace,
                format!("resources.{}", res.key()),
                res.label(cx),
                res.show(b, cx),
                res.show(d, cx),
            );
            row.mode = res.mode(b, d);
            out.push(row);
        }
    }
    if base.restart != draft.restart {
        out.push(change(
            Section::InPlace,
            "restart".to_owned(),
            t(cx, docker::FIELD_RESTART_POLICY_LABEL, &[]),
            restart_text(&base.restart),
            restart_text(&draft.restart),
        ));
    }
    network_changes(&base.networks, &draft.networks, out, cx);
}

fn map_changes(
    prefix: &str,
    label: impl Fn(&str) -> String,
    base: &BTreeMap<String, String>,
    draft: &BTreeMap<String, String>,
    out: &mut Vec<Change>,
    cx: &App,
) {
    let keys: BTreeSet<&String> = base.keys().chain(draft.keys()).collect();
    for key in keys {
        let (from, to) = (base.get(key), draft.get(key));
        if from != to {
            out.push(change(
                Section::Recreate,
                format!("{prefix}.{key}"),
                label(key),
                from.cloned()
                    .unwrap_or_else(|| t(cx, common::UNSET_STATUS, &[])),
                to.cloned()
                    .unwrap_or_else(|| t(cx, common::REMOVED_STATUS, &[])),
            ));
        }
    }
}

fn env_map(env: &[String]) -> BTreeMap<String, String> {
    env.iter()
        .map(|entry| {
            let (key, value) = entry.split_once('=').unwrap_or((entry, ""));
            (key.to_owned(), value.to_owned())
        })
        .collect()
}

fn port_text(p: &PortBinding, cx: &App) -> String {
    let port = if p.host_port.is_empty() {
        t(cx, docker::ENDPOINT_AUTOMATIC_OPTION, &[])
    } else {
        p.host_port.clone()
    };
    let host = if p.host_ip.is_empty() {
        port
    } else {
        format!("{}:{port}", p.host_ip)
    };
    let container = format!("{}/{}", p.container_port, p.proto);
    t(
        cx,
        docker::EDIT_PORT_MAPPING_LABEL,
        &[("host", host.into()), ("container", container.into())],
    )
}

fn mount_text(m: &EditMount, cx: &App) -> String {
    let path = format!("{} -> {}", m.source, m.target);
    if !m.read_only {
        return path;
    }
    let read_only = t(cx, docker::EDIT_READ_ONLY_SHORT_EXAMPLE, &[]);
    t(
        cx,
        common::WITH_DETAIL_LABEL,
        &[("first", path.into()), ("second", read_only.into())],
    )
}

fn set_changes(
    field: &str,
    label: &str,
    base: &[String],
    draft: &[String],
    out: &mut Vec<Change>,
    cx: &App,
) {
    let mut row = |from: String, to: String| {
        out.push(change(
            Section::Recreate,
            field.to_owned(),
            label.to_owned(),
            from,
            to,
        ));
    };
    for x in base.iter().filter(|x| !draft.contains(x)) {
        row(x.clone(), t(cx, common::REMOVED_STATUS, &[]));
    }
    for x in draft.iter().filter(|x| !base.contains(x)) {
        row(t(cx, common::STATE_NONE_OPTION, &[]), x.clone());
    }
}

fn mount_changes(base: &[EditMount], draft: &[EditMount], out: &mut Vec<Change>, cx: &App) {
    let mut row = |from: String, to: String| {
        out.push(change(
            Section::Recreate,
            "mounts".to_owned(),
            t(cx, docker::EDIT_MOUNT_LABEL, &[]),
            from,
            to,
        ));
    };
    for m in base {
        if !draft.iter().any(|d| !d.key.is_empty() && d.key == m.key) {
            row(mount_text(m, cx), t(cx, common::REMOVED_STATUS, &[]));
        }
    }
    for m in draft {
        if m.key.is_empty() {
            row(t(cx, common::STATE_NONE_OPTION, &[]), mount_text(m, cx));
        } else if let Some(was) = base.iter().find(|b| b.key == m.key)
            && was != m
        {
            row(mount_text(was, cx), mount_text(m, cx));
        }
    }
}

fn recreate_changes(base: &RecreateSpec, draft: &RecreateSpec, out: &mut Vec<Change>, cx: &App) {
    let scalars = [
        (
            "image",
            docker::FIELD_IMAGE_LABEL,
            base.image.clone(),
            draft.image.clone(),
        ),
        (
            "entrypoint",
            docker::FIELD_ENTRYPOINT_LABEL,
            base.entrypoint.join(" "),
            draft.entrypoint.join(" "),
        ),
        (
            "cmd",
            common::FIELD_COMMAND_LABEL,
            base.cmd.join(" "),
            draft.cmd.join(" "),
        ),
        (
            "user",
            common::USER_LABEL,
            base.user.clone(),
            draft.user.clone(),
        ),
        (
            "hostname",
            docker::EDIT_HOSTNAME_LABEL,
            base.hostname.clone(),
            draft.hostname.clone(),
        ),
    ];
    for (field, label, from, to) in scalars {
        if from != to {
            let or_none = |v: String| {
                if v.is_empty() {
                    t(cx, common::STATE_NONE_OPTION, &[])
                } else {
                    v
                }
            };
            out.push(change(
                Section::Recreate,
                field.to_owned(),
                t(cx, label, &[]),
                or_none(from),
                or_none(to),
            ));
        }
    }
    let variable = |key: &str| t(cx, docker::EDIT_VARIABLE_LABEL, &[("key", key.into())]);
    let (from, to) = (env_map(&base.env), env_map(&draft.env));
    map_changes("env", variable, &from, &to, out, cx);
    let labelled = |key: &str| t(cx, docker::RESOURCE_LABEL_KEY_LABEL, &[("key", key.into())]);
    map_changes("labels", labelled, &base.labels, &draft.labels, out, cx);
    let ports = |list: &[PortBinding]| list.iter().map(|p| port_text(p, cx)).collect::<Vec<_>>();
    let port_label = t(cx, common::PORT_LABEL, &[]);
    set_changes(
        "ports",
        &port_label,
        &ports(&base.ports),
        &ports(&draft.ports),
        out,
        cx,
    );
    mount_changes(&base.mounts, &draft.mounts, out, cx);
    let add = t(cx, docker::EDIT_ADD_CAP_LABEL, &[]);
    set_changes("capAdd", &add, &base.cap_add, &draft.cap_add, out, cx);
    let drop = t(cx, docker::EDIT_DROP_CAP_LABEL, &[]);
    set_changes("capDrop", &drop, &base.cap_drop, &draft.cap_drop, out, cx);
}

/// Every difference between a base and a draft, in-place rows first.
pub(super) fn changes(
    base: (&InPlaceSpec, &RecreateSpec),
    draft: (&InPlaceSpec, &RecreateSpec),
    cx: &App,
) -> Vec<Change> {
    let mut out = Vec::new();
    in_place_changes(base.0, draft.0, &mut out, cx);
    recreate_changes(base.1, draft.1, &mut out, cx);
    out
}

/// The in-place section as the engine can take it: edits needing a new container revert.
pub(super) fn in_place_for_apply(base: &InPlaceSpec, draft: &InPlaceSpec) -> InPlaceSpec {
    let mut out = draft.clone();
    for res in Res::ALL {
        if res.mode(&base.resources, &draft.resources) != Mode::Recreate {
            continue;
        }
        let mut from = base.resources.clone();
        if let (Some(to), Some(was)) = (
            res.number_mut(&mut out.resources),
            res.number_mut(&mut from),
        ) {
            *to = *was;
        }
        if let (Some(to), Some(was)) = (res.text_mut(&mut out.resources), res.text_mut(&mut from)) {
            to.clone_from(was);
        }
    }
    out
}

/// What is wrong with a draft, by the backend's field paths.
pub(super) type Errors = HashMap<String, String>;

fn is_cpu_set(value: &str) -> bool {
    value.split(',').all(|part| {
        let mut ends = part.split('-');
        let number = |v: Option<&str>| {
            v.is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()))
        };
        let first = number(ends.next());
        match ends.next() {
            None => first,
            Some(last) => first && number(Some(last)) && ends.next().is_none(),
        }
    })
}

fn is_name(value: &str) -> bool {
    let mut chars = value.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && value.len() > 1
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn resource_errors(r: &Resources, e: &mut Errors, cx: &App) {
    let mut put = |key: &str, text: String| {
        e.insert(format!("resources.{key}"), text);
    };
    let plain = |message| t(cx, message, &[]);
    let at_least = |min: i64| {
        t(
            cx,
            docker::EDIT_ERROR_AT_LEAST_ERROR,
            &[("min", min.into())],
        )
    };
    let range = |min: i64, max: i64| {
        t(
            cx,
            docker::EDIT_ERROR_RANGE_ERROR,
            &[("min", min.into()), ("max", max.into())],
        )
    };
    if r.memory != 0 && r.memory < MIN_MEMORY {
        let min = [("min", (MIN_MEMORY / MIB).into())];
        put("memory", t(cx, docker::EDIT_ERROR_MEMORY_MIN_ERROR, &min));
    }
    if r.memory != 0 && r.memory_reservation > r.memory {
        put(
            "memoryReservation",
            plain(docker::EDIT_ERROR_RESERVATION_MAX_ERROR),
        );
    }
    if r.memory_swap < -1 || (r.memory_swap > 0 && r.memory_swap < r.memory) {
        put("memorySwap", plain(docker::EDIT_ERROR_SWAP_MIN_ERROR));
    }
    if r.cpu_shares != 0 && r.cpu_shares < 2 {
        put("cpuShares", at_least(2));
    }
    if r.blkio_weight != 0 && !(10..=1000).contains(&r.blkio_weight) {
        put("blkioWeight", range(10, 1000));
    }
    if r.pids_limit < 0 {
        put("pidsLimit", plain(docker::EDIT_ERROR_NEGATIVE_ERROR));
    }
    if r.nano_cpus < 0 {
        put("nanoCpus", plain(docker::EDIT_ERROR_NEGATIVE_ERROR));
    }
    if r.nano_cpus != 0 && has_quota(r) {
        put("nanoCpus", plain(docker::EDIT_ERROR_CPUS_QUOTA_ERROR));
    }
    if r.cpu_quota != 0 && r.cpu_quota < 1000 {
        put("cpuQuota", at_least(1000));
    }
    if r.cpu_period != 0 && !(1000..=1_000_000).contains(&r.cpu_period) {
        put("cpuPeriod", range(1000, 1_000_000));
    }
    for (key, value) in [
        ("cpusetCpus", &r.cpuset_cpus),
        ("cpusetMems", &r.cpuset_mems),
    ] {
        if !value.is_empty() && !is_cpu_set(value) {
            put(key, plain(docker::EDIT_ERROR_CPUSET_FORM_ERROR));
        }
    }
}

fn port_errors(ports: &[PortBinding], e: &mut Errors, cx: &App) {
    let mut seen = HashSet::new();
    for p in ports {
        let key = port_text(p, cx);
        let host_ok = p.host_port.len() <= 5 && p.host_port.bytes().all(|b| b.is_ascii_digit());
        let error = if !(1..=65535).contains(&p.container_port) {
            Some(t(cx, docker::EDIT_ERROR_CONTAINER_PORT_ERROR, &[]))
        } else if !host_ok {
            Some(t(cx, docker::EDIT_ERROR_HOST_PORT_ERROR, &[]))
        } else if seen.contains(&key) {
            let port = [("port", key.clone().into())];
            Some(t(cx, docker::EDIT_ERROR_DUPLICATE_PORT_ERROR, &port))
        } else {
            None
        };
        if let Some(error) = error {
            e.insert("recreate.ports".to_owned(), error);
        }
        seen.insert(key);
    }
}

fn mount_errors(mounts: &[EditMount], e: &mut Errors, cx: &App) {
    let mut targets = HashSet::new();
    for m in mounts {
        let error = if !m.target.starts_with('/') {
            Some(t(cx, docker::EDIT_ERROR_TARGET_ABSOLUTE_ERROR, &[]))
        } else if targets.contains(&m.target) {
            let target = [("target", m.target.clone().into())];
            Some(t(cx, docker::EDIT_ERROR_DUPLICATE_TARGET_ERROR, &target))
        } else if m.source.is_empty() {
            Some(t(cx, docker::EDIT_ERROR_SOURCE_REQUIRED_ERROR, &[]))
        } else {
            None
        };
        if let Some(error) = error {
            e.insert("recreate.mounts".to_owned(), error);
        }
        targets.insert(&m.target);
    }
}

pub(super) fn field_errors(in_place: &InPlaceSpec, recreate: &RecreateSpec, cx: &App) -> Errors {
    let mut e = Errors::new();
    let put = |e: &mut Errors, key: &str, message| {
        e.insert(key.to_owned(), t(cx, message, &[]));
    };
    if !is_name(&in_place.name) {
        put(&mut e, "name", docker::EDIT_ERROR_NAME_FORM_ERROR);
    }
    resource_errors(&in_place.resources, &mut e, cx);
    let restart = &in_place.restart;
    if restart.max_retries < 0 || (restart.name != "on-failure" && restart.max_retries != 0) {
        put(&mut e, "restart", docker::EDIT_ERROR_MAX_RETRIES_ERROR);
    }
    if recreate.image.trim().is_empty() {
        put(
            &mut e,
            "recreate.image",
            docker::EDIT_ERROR_IMAGE_REQUIRED_ERROR,
        );
    }
    if recreate
        .env
        .iter()
        .any(|x| x.find('=').is_none_or(|i| i < 1))
    {
        put(&mut e, "recreate.env", docker::EDIT_ERROR_ENV_KEY_ERROR);
    }
    port_errors(&recreate.ports, &mut e, cx);
    mount_errors(&recreate.mounts, &mut e, cx);
    e
}
