//! The state of one host as Settings and the task badges show it. Events go in; the answer says
//! whether the windows hear of the change.

use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// No container yet.
    #[default]
    Absent,
    /// An image build runs.
    Building,
    /// The container exists and does not run.
    Stopped,
    /// The container starts; the runner has not answered yet.
    Starting,
    /// The runner link is up.
    Connected,
    /// The link is lost and dialled again.
    Reconnecting,
    /// Engine or container unreachable; still dialled.
    Offline,
    /// Needs the user, see the reason.
    Error,
}

impl State {
    /// The name on the wire.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Building => "building",
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Connected => "connected",
            Self::Reconnecting => "reconnecting",
            Self::Offline => "offline",
            Self::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Info {
    pub state: State,
    /// Set with [`State::Error`].
    pub reason: String,
    /// The last built image.
    pub image: String,
    /// What the container's runner reported at its handshake.
    pub runner_version: String,
    /// The container runs an older image than the last build.
    pub recreate_pending: bool,
}

/// What the engine says about a host's container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContainerStatus {
    pub exists: bool,
    pub running: bool,
    /// The image the container was made from.
    pub image: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    EngineDown,
    /// The text the user reads.
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Connected,
    Reconnecting,
    Offline,
    /// The runner refused the link.
    Failed(String),
}

/// Steps of one host run one at a time; each that starts ends in one of the other events.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    BuildStarted,
    /// `before` is the info the build started from.
    BuildFailed {
        before: Info,
        failure: Failure,
    },
    Built {
        image: String,
        before: State,
        container: ContainerStatus,
    },
    StartRequested,
    /// The runner answered a start from `image`.
    Started {
        image: String,
        runner_version: String,
        container_image: String,
    },
    /// The runner did not answer in time and did not refuse.
    StartUnanswered,
    Failed(Failure),
    Link(Link),
    Stopped,
}

/// The state after a build: a link that was up or dialling keeps its state, else the container
/// says.
pub fn settled(before: State, container: &ContainerStatus) -> State {
    match before {
        State::Connected | State::Reconnecting | State::Offline => before,
        _ if container.exists => State::Stopped,
        _ => State::Absent,
    }
}

impl Info {
    fn set(&mut self, state: State, reason: &str) {
        self.state = state;
        reason.clone_into(&mut self.reason);
    }

    fn fail(&mut self, failure: Failure) {
        match failure {
            Failure::EngineDown => self.set(State::Offline, ""),
            Failure::Other(reason) => self.set(State::Error, &reason),
        }
    }

    /// True when the info changed.
    pub fn apply(&mut self, event: Event) -> bool {
        let before_event = self.clone();
        match event {
            Event::BuildStarted => self.set(State::Building, ""),
            Event::BuildFailed { before, failure } => {
                *self = before;
                self.fail(failure);
            }
            Event::Built {
                image,
                before,
                container,
            } => {
                self.recreate_pending = container.exists && container.image != image;
                self.image = image;
                self.set(settled(before, &container), "");
            }
            Event::StartRequested => self.set(State::Starting, ""),
            Event::Started {
                image,
                runner_version,
                container_image,
            } => {
                self.set(State::Connected, "");
                self.runner_version = runner_version;
                self.recreate_pending = !container_image.is_empty() && container_image != image;
            }
            Event::StartUnanswered => {
                // The link keeps dialling, so the host is offline, not still starting.
                if self.state == State::Starting {
                    self.set(State::Offline, "");
                }
            }
            Event::Failed(failure) => self.fail(failure),
            Event::Link(Link::Connected) => self.set(State::Connected, ""),
            Event::Link(Link::Reconnecting) => self.set(State::Reconnecting, ""),
            Event::Link(Link::Offline) => self.set(State::Offline, ""),
            Event::Link(Link::Failed(reason)) => self.set(State::Error, &reason),
            Event::Stopped => {
                self.set(State::Stopped, "");
                self.runner_version.clear();
            }
        }
        *self != before_event
    }

    /// False while the link is down: work that needs the host now refuses at once. A host never
    /// started is ready, since the work starts it.
    pub fn ready(&self) -> bool {
        !matches!(self.state, State::Reconnecting | State::Offline)
    }

    /// A link made earlier is no use: the host has to be started again.
    pub fn needs_start(&self) -> bool {
        matches!(self.state, State::Stopped | State::Error)
    }
}

const BUILD_LOG_CAP: usize = 256 << 10;

/// The newest 256 KiB of a build's output.
#[derive(Default)]
pub struct BuildLog {
    bytes: VecDeque<u8>,
}

impl BuildLog {
    pub fn push(&mut self, chunk: &[u8]) {
        let tail = &chunk[chunk.len().saturating_sub(BUILD_LOG_CAP)..];
        let over = (self.bytes.len() + tail.len()).saturating_sub(BUILD_LOG_CAP);
        self.bytes.drain(..over);
        self.bytes.extend(tail);
    }

    pub fn clear(&mut self) {
        self.bytes = VecDeque::new();
    }

    /// The cut at the front may fall inside a character; that one shows as a replacement mark.
    pub fn text(&self) -> String {
        let (front, back) = self.bytes.as_slices();
        String::from_utf8_lossy(&[front, back].concat()).into_owned()
    }
}
