//! Session state by tab id and the routing of decoded output: sinks, the bounded drain queue for
//! output that comes before a sink, held output while a moved terminal is adopted, and the screen
//! snapshot a move carries.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use unicode_normalization::UnicodeNormalization as _;

/// Output queued per tab before a sink attaches; the oldest chunk drops past this.
pub const DRAIN_LIMIT_BYTES: usize = 256 * 1024;

/// Receives a terminal's output while the registry is borrowed: never read the registry from it.
type Sink = Box<dyn FnMut(&[u8])>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    Running,
    Exited,
    Failed,
}

impl Status {
    fn live(self) -> bool {
        matches!(self, Self::Starting | Self::Running)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalSession {
    pub tab_id: String,
    pub code_repo_id: String,
    /// Absolute and canonical.
    pub cwd: String,
    /// Empty means a plain login shell.
    pub command: String,
    pub status: Status,
    pub exit_code: Option<i64>,
    pub error: Option<String>,
    pub shell: String,
}

impl TerminalSession {
    /// A terminal that already runs in `cwd`, as the server reports one that another view takes.
    #[must_use]
    pub fn running(tab_id: &str, cwd: &str) -> Self {
        Self {
            tab_id: tab_id.to_owned(),
            code_repo_id: String::new(),
            cwd: cwd.to_owned(),
            command: String::new(),
            status: Status::Running,
            exit_code: None,
            error: None,
            shell: String::new(),
        }
    }
}

/// One terminal event with its data already decoded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub terminal_id: String,
    pub bytes: Vec<u8>,
    /// Cumulative bytes routed; Docker exec events carry none.
    pub end: Option<i64>,
    pub exited: bool,
    pub exit_code: Option<i64>,
    pub error: String,
}

/// What an Adopt or Claim answer held, data decoded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AdoptedOutput {
    pub data: Vec<u8>,
    pub end: i64,
    pub truncated: bool,
    pub exited: bool,
    pub exit_code: Option<i64>,
    pub error: String,
}

/// One [`Terminals::begin_adopt`], named again to [`Terminals::fail_adopt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adoption {
    /// The terminal is running, so its output is to be taken over.
    pub running: bool,
    /// Set for a claim.
    claim: Option<u64>,
}

#[derive(Default)]
struct Drain {
    chunks: VecDeque<Vec<u8>>,
    bytes: usize,
}

/// NFC, and no trailing separator; a lone root keeps its one. The web's rule, so both name a
/// directory alike.
pub fn canonical_path(path: &str) -> String {
    let normalized: String = path.nfc().collect();
    let stripped = normalized.trim_end_matches(['/', '\\']);
    if stripped.is_empty() && normalized.starts_with(['/', '\\']) {
        return normalized[..1].to_owned();
    }
    stripped.to_owned()
}

#[derive(Default)]
pub struct Terminals {
    sessions: BTreeMap<String, TerminalSession>,
    /// Home directory for an unscoped launch; empty until hydrated.
    pub default_cwd: String,
    sinks: HashMap<String, (u64, Sink)>,
    next_sink: u64,
    drains: HashMap<String, Drain>,
    /// Cumulative bytes routed per terminal: a move waits for every event sent before it.
    routed_end: HashMap<String, i64>,
    /// Ids whose output is queued until the Adopt answer says where the held bytes end.
    adopting: HashMap<String, Vec<(i64, Vec<u8>)>>,
    /// Source-window screens waiting for the new sink; written first, exempt from the cap.
    snapshots: HashMap<String, String>,
    /// Writes a shown screen out as text and escapes, newest lines within the given bytes.
    serializers: HashMap<String, Box<dyn Fn(usize) -> String>>,
    last_size: HashMap<String, (i64, i64)>,
    /// The claim that made each claimed entry. A status event changes the entry, not this.
    claims: HashMap<String, u64>,
    next_claim: u64,
    /// Ids a move is taking away; an adopt in this process takes one back out.
    leaving: HashSet<String>,
}

impl Terminals {
    pub fn session(&self, tab_id: &str) -> Option<&TerminalSession> {
        self.sessions.get(tab_id)
    }

    pub fn sessions(&self) -> impl Iterator<Item = &TerminalSession> {
        self.sessions.values()
    }

    pub fn last_size(&self, tab_id: &str) -> Option<(i64, i64)> {
        self.last_size.get(tab_id).copied()
    }

    pub fn set_size(&mut self, tab_id: &str, cols: i64, rows: i64) {
        self.last_size.insert(tab_id.to_owned(), (cols, rows));
    }

    /// Registers a launching session before any await, so a mount meanwhile sees one and opens
    /// no second.
    pub fn register(&mut self, tab_id: &str, code_repo_id: &str, cwd: &str, command: &str) {
        // A launch owns the entry from now: a claim that fails later leaves it.
        self.claims.remove(tab_id);
        self.sessions.insert(
            tab_id.to_owned(),
            TerminalSession {
                tab_id: tab_id.to_owned(),
                code_repo_id: code_repo_id.to_owned(),
                cwd: canonical_path(cwd),
                command: command.to_owned(),
                status: Status::Starting,
                exit_code: None,
                error: None,
                shell: String::new(),
            },
        );
    }

    pub fn set_shell(&mut self, tab_id: &str, shell: String) {
        if let Some(session) = self.sessions.get_mut(tab_id) {
            session.shell = shell;
        }
    }

    pub fn fail(&mut self, tab_id: &str, error: String) {
        if let Some(session) = self.sessions.get_mut(tab_id) {
            session.status = Status::Failed;
            session.error = Some(error);
        }
    }

    /// Claim of a terminal no window owns: the session exists from now, starting until
    /// [`Terminals::replay_adopted`]; output queues meanwhile.
    pub fn begin_claim(&mut self, tab_id: &str, code_repo_id: &str, cwd: &str, command: &str) {
        self.register(tab_id, code_repo_id, cwd, command);
        self.adopting.insert(tab_id.to_owned(), Vec::new());
    }

    /// A refused claim: drops the queued output. The session stays for the caller to forget; the
    /// terminal belongs to another window.
    pub fn end_claim_failed(&mut self, tab_id: &str) {
        self.adopting.remove(tab_id);
    }

    /// Count of live sessions at `path`; an exited shell repaints the row though its tab stays.
    pub fn count_at_path(&self, path: &str) -> usize {
        let target = canonical_path(path);
        self.sessions
            .values()
            .filter(|s| s.cwd == target && s.status.live())
            .count()
    }

    /// Drops every local trace; the caller also drops the ordered-write lane.
    pub fn forget(&mut self, tab_id: &str) {
        self.sessions.remove(tab_id);
        self.last_size.remove(tab_id);
        self.sinks.remove(tab_id);
        self.drains.remove(tab_id);
        self.routed_end.remove(tab_id);
        self.adopting.remove(tab_id);
        self.snapshots.remove(tab_id);
        self.serializers.remove(tab_id);
        self.claims.remove(tab_id);
        self.leaving.remove(tab_id);
    }

    /// A move starts taking the session to another window.
    pub fn leave(&mut self, tab_id: &str) {
        self.leaving.insert(tab_id.to_owned());
    }

    /// The move ended: forgets the session, unless the other window, in this process, adopted it
    /// first. `false` then.
    pub fn forget_left(&mut self, tab_id: &str) -> bool {
        let left = self.leaving.contains(tab_id);
        if left {
            self.forget(tab_id);
        }
        left
    }

    /// One terminal event: bytes to a sink or the drain, the end noted, the status applied.
    pub fn receive(&mut self, output: Output) {
        let Output {
            terminal_id,
            bytes,
            end,
            exited,
            exit_code,
            error,
        } = output;
        if !bytes.is_empty() {
            self.route_data(&terminal_id, bytes, end.unwrap_or(0));
        }
        if let Some(end) = end {
            self.routed_end.insert(terminal_id.clone(), end);
        }
        self.apply_status(&terminal_id, exited, exit_code, &error);
    }

    /// Whether every event up to `end` is routed: the move's wait condition.
    pub fn routed_reached(&self, tab_id: &str, end: i64) -> bool {
        self.routed_end.get(tab_id).copied().unwrap_or(0) >= end
    }

    pub fn is_running(&self, tab_id: &str) -> bool {
        self.sessions
            .get(tab_id)
            .is_some_and(|s| s.status == Status::Running)
    }

    /// Drain branch checks the session first, or output after close would leak.
    fn route_data(&mut self, tab_id: &str, bytes: Vec<u8>, end: i64) {
        if let Some(queue) = self.adopting.get_mut(tab_id) {
            queue.push((end, bytes));
        } else if let Some((_, sink)) = self.sinks.get_mut(tab_id) {
            sink(&bytes);
        } else if self.sessions.contains_key(tab_id) {
            self.append_drain(tab_id, bytes, true);
        }
    }

    fn append_drain(&mut self, tab_id: &str, bytes: Vec<u8>, bounded: bool) {
        let drain = self.drains.entry(tab_id.to_owned()).or_default();
        drain.bytes += bytes.len();
        drain.chunks.push_back(bytes);
        while bounded && drain.bytes > DRAIN_LIMIT_BYTES && drain.chunks.len() > 1 {
            if let Some(dropped) = drain.chunks.pop_front() {
                drain.bytes -= dropped.len();
            }
        }
    }

    /// Total queued bytes, for the debug probe.
    pub fn drain_bytes(&self) -> usize {
        self.drains.values().map(|d| d.bytes).sum()
    }

    fn apply_status(&mut self, tab_id: &str, exited: bool, code: Option<i64>, error: &str) {
        let Some(session) = self.sessions.get_mut(tab_id) else {
            return;
        };
        if exited {
            session.status = if error.is_empty() {
                Status::Exited
            } else {
                Status::Failed
            };
            session.exit_code = code;
            session.error = (!error.is_empty()).then(|| error.to_owned());
        } else if session.status == Status::Starting {
            session.status = Status::Running;
        }
    }

    /// Attaches `sink` as the tab's output handler: the snapshot first, then the drained chunks.
    /// Returns a token for [`Terminals::detach_sink`].
    pub fn attach_sink(&mut self, tab_id: &str, mut sink: impl FnMut(&[u8]) + 'static) -> u64 {
        if let Some(snapshot) = self.snapshots.remove(tab_id) {
            sink(snapshot.as_bytes());
        }
        if let Some(drain) = self.drains.remove(tab_id) {
            for chunk in drain.chunks {
                sink(&chunk);
            }
        }
        self.next_sink += 1;
        self.sinks
            .insert(tab_id.to_owned(), (self.next_sink, Box::new(sink)));
        self.next_sink
    }

    /// Detaches only the sink the token names; a newer one stays.
    pub fn detach_sink(&mut self, tab_id: &str, token: u64) {
        if self.sinks.get(tab_id).is_some_and(|(t, _)| *t == token) {
            self.sinks.remove(tab_id);
        }
    }

    pub fn has_sink(&self, tab_id: &str) -> bool {
        self.sinks.contains_key(tab_id)
    }

    /// Registers how the tab's screen is written out for a move.
    pub fn attach_serializer(&mut self, tab_id: &str, write: impl Fn(usize) -> String + 'static) {
        self.serializers.insert(tab_id.to_owned(), Box::new(write));
    }

    /// The tab's screen within `max_bytes`; a tab no view ever showed gives its queued output.
    pub fn screen_text(&self, tab_id: &str, max_bytes: usize) -> String {
        if let Some(write) = self.serializers.get(tab_id) {
            return write(max_bytes);
        }
        let mut text = self.snapshots.get(tab_id).cloned().unwrap_or_default();
        for chunk in self.drains.get(tab_id).into_iter().flat_map(|d| &d.chunks) {
            text.push_str(&String::from_utf8_lossy(chunk));
        }
        let from = text.ceil_char_boundary(text.len().saturating_sub(max_bytes));
        text.split_off(from)
    }

    fn deliver(&mut self, tab_id: &str, bytes: Vec<u8>) {
        if let Some((_, sink)) = self.sinks.get_mut(tab_id) {
            sink(&bytes);
        } else {
            self.append_drain(tab_id, bytes, false);
        }
    }

    /// Writes what the Adopt answer held, then the newer live chunks that came meanwhile.
    /// `truncated_notice` is the localised line shown when the held buffer overflowed.
    pub fn replay_adopted(&mut self, tab_id: &str, result: AdoptedOutput, truncated_notice: &str) {
        if result.truncated {
            self.deliver(
                tab_id,
                format!("\r\n\x1b[2m{truncated_notice}\x1b[0m\r\n").into_bytes(),
            );
        }
        if !result.data.is_empty() {
            self.deliver(tab_id, result.data);
        }
        // Live events only note ends this window saw; an idle terminal's next move waits for none.
        let seen = self.routed_end.get(tab_id).copied().unwrap_or(0);
        self.routed_end
            .insert(tab_id.to_owned(), seen.max(result.end));
        for (end, bytes) in self.adopting.remove(tab_id).unwrap_or_default() {
            if end > result.end {
                self.deliver(tab_id, bytes);
            }
        }
        self.apply_status(tab_id, result.exited, result.exit_code, &result.error);
    }

    /// Target side of a tab move: re-creates the entry. When the answer says the terminal is
    /// running, it must take over its output: the caller then calls Adopt (or Claim) and
    /// [`Terminals::replay_adopted`], or [`Terminals::fail_adopt`] on error. A claim of an id
    /// that already has a session does nothing and returns `None`.
    pub fn begin_adopt(
        &mut self,
        entry: TerminalSession,
        size: (i64, i64),
        snapshot: &str,
        claim: bool,
    ) -> Option<Adoption> {
        if claim && self.sessions.contains_key(&entry.tab_id) {
            return None;
        }
        let tab_id = entry.tab_id.clone();
        // Arrived before the source let go: the source's screen is replaced by the moved one.
        if self.leaving.remove(&tab_id) {
            self.sinks.remove(&tab_id);
            self.drains.remove(&tab_id);
            self.serializers.remove(&tab_id);
            self.snapshots.remove(&tab_id);
        }
        let running = entry.status == Status::Running;
        self.last_size.insert(tab_id.clone(), size);
        self.sessions.insert(tab_id.clone(), entry);
        let claim = claim.then(|| {
            self.next_claim += 1;
            self.claims.insert(tab_id.clone(), self.next_claim);
            self.next_claim
        });
        if !snapshot.is_empty() {
            self.snapshots.insert(tab_id.clone(), snapshot.to_owned());
        }
        if running {
            self.adopting.insert(tab_id, Vec::new());
        }
        Some(Adoption { running, claim })
    }

    /// A refused claim leaves no trace unless a launch registered the id meanwhile; a failed
    /// move marks the session failed.
    pub fn fail_adopt(&mut self, tab_id: &str, adoption: Adoption, error: String) {
        self.adopting.remove(tab_id);
        if let Some(claim) = adoption.claim {
            if self.claims.get(tab_id) == Some(&claim) {
                self.forget(tab_id);
            }
            return;
        }
        self.fail(tab_id, error);
    }

    /// The backend died and every process with it: ends what runs or starts, with `message`, and
    /// drops the adoptions still waiting. Returns the ids it ended.
    pub fn end_all(&mut self, message: &str) -> Vec<String> {
        self.adopting.clear();
        self.claims.clear();
        let ended: Vec<String> = self
            .sessions
            .values()
            .filter(|s| s.status.live())
            .map(|s| s.tab_id.clone())
            .collect();
        for id in &ended {
            self.apply_status(id, true, None, message);
        }
        ended
    }

    /// Status a moving terminal reports: one the backend says is not live is never sent as
    /// running, even if no exit event arrived.
    pub fn move_status(&self, tab_id: &str, live: bool) -> Option<Status> {
        let status = self.sessions.get(tab_id)?.status;
        Some(match (live, status) {
            (true, _) => Status::Running,
            (false, Status::Running) => Status::Exited,
            (false, Status::Starting) => Status::Running,
            (false, other) => other,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    fn out(id: &str, bytes: &[u8], end: Option<i64>) -> Output {
        Output {
            terminal_id: id.into(),
            bytes: bytes.to_vec(),
            end,
            ..Output::default()
        }
    }

    type Got = Rc<RefCell<Vec<u8>>>;

    fn collector() -> (Got, impl FnMut(&[u8]) + 'static) {
        let got = Rc::new(RefCell::new(Vec::new()));
        let sink = {
            let got = got.clone();
            move |b: &[u8]| got.borrow_mut().extend_from_slice(b)
        };
        (got, sink)
    }

    #[test]
    fn drain_drops_oldest_past_the_cap_but_keeps_one_chunk() {
        let mut t = Terminals::default();
        t.register("a", "r", "/x", "");
        let chunk = vec![1u8; DRAIN_LIMIT_BYTES / 2 + 1];
        for _ in 0..3 {
            t.receive(out("a", &chunk, None));
        }
        assert_eq!(t.drain_bytes(), chunk.len());
        t.receive(out("a", &vec![0u8; DRAIN_LIMIT_BYTES * 2], None));
        assert_eq!(t.drain_bytes(), DRAIN_LIMIT_BYTES * 2);
    }

    #[test]
    fn output_after_forget_is_not_kept() {
        let mut t = Terminals::default();
        t.register("a", "r", "/x", "");
        t.forget("a");
        t.receive(out("a", b"late", None));
        assert_eq!(t.drain_bytes(), 0);
    }

    #[test]
    fn sink_gets_snapshot_then_drain_then_live() {
        let mut t = Terminals::default();
        t.register("a", "r", "/x", "");
        t.receive(out("a", b"2", None));
        t.snapshots.insert("a".into(), "1".into());
        let (got, sink) = collector();
        t.attach_sink("a", sink);
        t.receive(out("a", b"3", None));
        assert_eq!(&*got.borrow(), b"123");
    }

    #[test]
    fn adopt_replays_held_then_only_newer_live_chunks() {
        let mut t = Terminals::default();
        let entry = TerminalSession {
            tab_id: "a".into(),
            code_repo_id: "r".into(),
            cwd: "/x".into(),
            command: String::new(),
            status: Status::Running,
            exit_code: None,
            error: None,
            shell: String::new(),
        };
        assert!(
            t.begin_adopt(entry, (80, 24), "", false)
                .is_some_and(|a| a.running)
        );
        // Two live chunks arrive while the Adopt call is out; the held buffer covers up to 10.
        t.receive(out("a", b"old", Some(8)));
        t.receive(out("a", b"new", Some(14)));
        let (got, sink) = collector();
        t.attach_sink("a", sink);
        t.replay_adopted(
            "a",
            AdoptedOutput {
                data: b"HELD".to_vec(),
                end: 10,
                ..AdoptedOutput::default()
            },
            "cut",
        );
        assert_eq!(&*got.borrow(), b"HELDnew");
        assert!(t.routed_reached("a", 14));
        t.receive(out("a", b"x", Some(15)));
        assert_eq!(&*got.borrow(), b"HELDnewx");
    }

    #[test]
    fn exit_with_error_fails_and_claim_refusal_leaves_no_trace() {
        let mut t = Terminals::default();
        t.register("a", "r", "/x", "");
        t.receive(out("a", b"", None));
        assert_eq!(t.session("a").unwrap().status, Status::Running);
        t.receive(Output {
            terminal_id: "a".into(),
            exited: true,
            exit_code: Some(1),
            error: "boom".into(),
            ..Output::default()
        });
        assert_eq!(t.session("a").unwrap().status, Status::Failed);
        assert_eq!(t.count_at_path("/x/"), 0);

        let entry = TerminalSession {
            tab_id: "b".into(),
            code_repo_id: "r".into(),
            cwd: "/y".into(),
            command: String::new(),
            status: Status::Running,
            exit_code: None,
            error: None,
            shell: String::new(),
        };
        let adoption = t.begin_adopt(entry, (1, 1), "", true).unwrap();
        // A status event before the refusal changes the entry, not whose it is.
        t.receive(Output {
            terminal_id: "b".into(),
            exited: true,
            ..Output::default()
        });
        t.fail_adopt("b", adoption, "no".into());
        assert!(t.session("b").is_none());
    }

    #[test]
    fn end_all_ends_what_lives_and_drops_queued_adoptions() {
        let mut t = Terminals::default();
        t.register("starting", "r", "/x", "");
        t.register("running", "r", "/x", "");
        t.receive(out("running", b"", None));
        t.register("done", "r", "/x", "");
        t.receive(Output {
            terminal_id: "done".into(),
            exited: true,
            exit_code: Some(0),
            ..Output::default()
        });
        let entry = TerminalSession {
            tab_id: "moving".into(),
            status: Status::Running,
            ..t.session("running").unwrap().clone()
        };
        let adoption = t.begin_adopt(entry, (80, 24), "", true).unwrap();
        t.receive(out("moving", b"held", Some(4)));

        assert_eq!(t.end_all("gone"), ["moving", "running", "starting"]);
        for id in ["starting", "running", "moving"] {
            let session = t.session(id).unwrap();
            assert_eq!(session.status, Status::Failed);
            assert_eq!(session.error.as_deref(), Some("gone"));
        }
        assert_eq!(t.session("done").unwrap().status, Status::Exited);
        // A refusal that comes late neither forgets the session nor keeps the queued output.
        t.fail_adopt("moving", adoption, "no".into());
        assert!(t.session("moving").is_some());
        let (got, sink) = collector();
        t.attach_sink("moving", sink);
        assert!(got.borrow().is_empty());
    }

    #[test]
    fn a_move_that_ends_after_the_adopt_keeps_the_session() {
        let mut t = Terminals::default();
        t.register("a", "r", "/x", "");
        t.receive(out("a", b"", None));
        let (old, sink) = collector();
        t.attach_sink("a", sink);
        let entry = t.session("a").unwrap().clone();

        // Both windows share the store: the target adopts, then the source hears of the move.
        t.leave("a");
        t.begin_adopt(entry.clone(), (80, 24), "screen", false);
        assert!(!t.has_sink("a"));
        let (new, sink) = collector();
        t.attach_sink("a", sink);
        assert!(!t.forget_left("a"));
        t.replay_adopted("a", AdoptedOutput::default(), "");
        t.receive(out("a", b"next", Some(4)));
        assert_eq!(*new.borrow(), b"screennext");
        assert!(old.borrow().is_empty());

        // The other order: the source lets go first.
        t.leave("a");
        assert!(t.forget_left("a"));
        assert!(t.session("a").is_none());
    }

    #[test]
    fn move_status_never_reports_a_dead_session_running() {
        let mut t = Terminals::default();
        t.register("a", "r", "/x", "");
        t.receive(out("a", b"", None));
        assert_eq!(t.move_status("a", false), Some(Status::Exited));
        assert_eq!(t.move_status("a", true), Some(Status::Running));
    }

    #[test]
    fn canonical_path_strips_trailing_separators_but_keeps_a_root() {
        assert_eq!(canonical_path("/a/b//"), "/a/b");
        assert_eq!(canonical_path("/"), "/");
        assert_eq!(canonical_path("C:\\x\\"), "C:\\x");
    }
}
