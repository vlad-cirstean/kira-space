//! Containers, grouped by Compose project.

use std::collections::{BTreeMap, BTreeSet};

use kira_i18n::collate::natural_cmp;
use kira_i18n::message::Message;
use kira_i18n::messages::catalog::{common, docker};
use kira_ui::controls::Tone;
use kira_wire::docker::Container;

use crate::matches_query;

use super::common::group_key;

pub struct ContainerFilter<'a> {
    pub query: &'a str,
    pub show_stopped: bool,
    pub collapsed: &'a [String],
}

impl ContainerFilter<'_> {
    fn searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    fn keeps(&self, c: &Container) -> bool {
        (self.show_stopped || is_active(&c.state))
            && [&c.name, &c.image, &c.compose_project, &c.compose_service]
                .iter()
                .any(|v| matches_query(v, self.query))
    }
}

#[derive(Clone)]
pub enum ContainerRow<'a> {
    Group {
        project: &'a str,
        /// The visible containers of the project, listed even while it is closed.
        members: Vec<&'a Container>,
        open: bool,
    },
    Container {
        container: &'a Container,
        grouped: bool,
    },
}

impl ContainerRow<'_> {
    pub fn key(&self) -> String {
        match self {
            Self::Group { project, .. } => group_key(project),
            Self::Container { container, .. } => container.id.clone(),
        }
    }

    /// Running and total members of a group row.
    pub fn counts(&self) -> (usize, usize) {
        match self {
            Self::Group { members, .. } => (
                members.iter().filter(|c| c.state == "running").count(),
                members.len(),
            ),
            Self::Container { .. } => (0, 0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GroupAction {
    Start,
    Stop,
}

impl GroupAction {
    /// The members the group's button acts on.
    pub fn targets<'a>(self, members: &[&'a Container]) -> Vec<&'a Container> {
        members
            .iter()
            .filter(|c| match self {
                Self::Start => c.state != "running",
                Self::Stop => is_active(&c.state),
            })
            .copied()
            .collect()
    }
}

/// Projects by name, then the containers outside any project; a search opens every group.
pub fn container_rows<'a>(
    containers: &'a [Container],
    filter: &ContainerFilter<'_>,
) -> Vec<ContainerRow<'a>> {
    let mut by_project: BTreeMap<&str, Vec<&Container>> = BTreeMap::new();
    for c in containers.iter().filter(|c| filter.keeps(c)) {
        by_project.entry(&c.compose_project).or_default().push(c);
    }
    for members in by_project.values_mut() {
        members.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    }
    let loose = by_project.remove("").unwrap_or_default();
    let mut projects: Vec<_> = by_project.into_iter().collect();
    projects.sort_by(|a, b| natural_cmp(a.0, b.0));

    let collapsed: BTreeSet<&str> = filter.collapsed.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for (project, members) in projects {
        let open = filter.searching() || !collapsed.contains(project);
        let shown = if open { members.clone() } else { Vec::new() };
        out.push(ContainerRow::Group {
            project,
            members,
            open,
        });
        out.extend(shown.into_iter().map(|container| ContainerRow::Container {
            container,
            grouped: true,
        }));
    }
    out.extend(loose.into_iter().map(|container| ContainerRow::Container {
        container,
        grouped: false,
    }));
    out
}

/// Title and hint of an empty list; `any` says the engine has containers at all.
pub fn container_empty(any: bool, filter: &ContainerFilter<'_>) -> (Message, Message) {
    if filter.searching() {
        (
            common::STATE_NO_MATCHES_EMPTY,
            docker::CONTAINER_NO_MATCHES_EMPTY_HINT,
        )
    } else if any && !filter.show_stopped {
        (
            docker::CONTAINER_NO_RUNNING_EMPTY,
            docker::CONTAINER_NO_RUNNING_EMPTY_HINT,
        )
    } else {
        (
            docker::CONTAINER_NONE_EMPTY,
            docker::CONTAINER_NONE_EMPTY_HINT,
        )
    }
}

pub fn is_active(state: &str) -> bool {
    matches!(state, "running" | "paused" | "restarting")
}

pub fn state_tone(state: &str) -> Tone {
    match state {
        "running" => Tone::Ok,
        "paused" | "restarting" => Tone::Warn,
        "dead" => Tone::Error,
        _ => Tone::Muted,
    }
}

/// Published host ports in order, each once: IPv4 and IPv6 bindings repeat.
pub fn published_ports(container: &Container) -> Vec<String> {
    let ports: BTreeSet<i64> = container
        .ports
        .iter()
        .map(|p| p.public_port)
        .filter(|p| *p > 0)
        .collect();
    ports.iter().map(ToString::to_string).collect()
}

/// The lowest published port, then how many more. Empty when nothing is published.
pub fn port_label(container: &Container) -> String {
    let ports = published_ports(container);
    match ports.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [first, rest @ ..] => format!("{first} +{}", rest.len()),
    }
}

/// A grouped Compose container already sits under its project's mark.
pub fn shows_origin(container: &Container, grouped: bool) -> bool {
    !container.origin.is_empty() && !(container.origin == "compose" && grouped)
}
