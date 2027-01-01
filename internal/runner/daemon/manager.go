package daemon

import (
	"context"
	"encoding/json"
	"errors"
	"io/fs"
	"log/slog"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"sync"
	"sync/atomic"
	"syscall"
	"time"

	"github.com/google/renameio/v2"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/shirou/gopsutil/v4/process"
)

var (
	ErrBadSpec      = errors.New("runner: spawn needs argv and mode pty or pipe")
	ErrBadSession   = errors.New("runner: invalid session id")
	ErrSpecConflict = errors.New("runner: session exists with a different spec")
	ErrRunning      = errors.New("runner: session still running")
	ErrNoSession    = errors.New("runner: no such session")
	ErrClosed       = errors.New("runner: manager closed")
)

var sessionID = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$`)

// Config configures a Manager. Zero fields take the defaults noted.
type Config struct {
	Dir string // state dir; journals live in <Dir>/journal/<session>
	// Journal tunes every session journal (FS, SegmentSize, OutputRetain, retry). SyncInterval
	// and OnPause are the Manager's.
	Journal journal.SessionOptions
	// TailBytes bounds the in-memory tail that serves live streams and the repaint window of an
	// attach that fell behind retention. Default 1 MiB.
	TailBytes int
	// FlushGap is the pause between group commits. Default 10 ms.
	FlushGap time.Duration
	// DrainGrace is how long a stream of an exited child may stay silent but open before it is cut.
	// Output already written is always read. Default 2 s.
	DrainGrace time.Duration
	// UserEnv is the environment of a child spawned without SpawnSpec.Env; nil keeps the process
	// environment.
	UserEnv *loginshell.UserEnv
	Now     func() time.Time // payload timestamps only, never order. Default time.Now.
	Log     *slog.Logger     // default discards
}

func (c *Config) defaults() {
	if c.TailBytes == 0 {
		c.TailBytes = 1 << 20
	}
	if c.FlushGap == 0 {
		c.FlushGap = 10 * time.Millisecond
	}
	if c.DrainGrace == 0 {
		c.DrainGrace = 2 * time.Second
	}
	if c.Now == nil {
		c.Now = time.Now
	}
	if c.Log == nil {
		c.Log = slog.New(slog.DiscardHandler)
	}
}

// meta is <session dir>/session.json: what the daemon needs after its own restart.
type meta struct {
	Mode    string             `json:"mode"`
	Digest  string             `json:"digest"`
	Pid     int                `json:"pid,omitempty"` // child pid, also its pgid (Setsid)
	StartMs int64              `json:"startMs,omitempty"`
	Exited  bool               `json:"exited,omitempty"`
	Exit    *proto.ExitPayload `json:"exit,omitempty"`
	Tag     proto.Tag          `json:"tag,omitzero"`
}

func metaPath(dir string) string { return filepath.Join(dir, "session.json") }

func readMeta(dir string) (meta, error) {
	var m meta
	b, err := os.ReadFile(metaPath(dir))
	if err != nil {
		return m, err
	}
	return m, json.Unmarshal(b, &m)
}

func writeMeta(dir string, mutate func(*meta)) error {
	m, err := readMeta(dir)
	if err != nil && !errors.Is(err, fs.ErrNotExist) {
		return err
	}
	mutate(&m)
	b, err := json.Marshal(m)
	if err != nil {
		return err
	}
	return renameio.WriteFile(metaPath(dir), b, 0o600)
}

// Manager owns every session of one daemon.
type Manager struct {
	cfg    Config
	root   string
	ctx    context.Context
	cancel context.CancelFunc

	mu       sync.Mutex
	sessions map[string]*Session
	starting map[string]*pendingStart // ids whose start runs outside mu
	closed   bool
}

// pendingStart reserves a session id while its child starts, so a slow start (journal open, a
// disk-full wait) never holds Manager.mu. done closes once the id is published or released.
type pendingStart struct {
	digest string
	done   chan struct{}
}

// NewManager opens the journals left by an earlier daemon. A session whose child was running then
// is ended: leftover process groups are killed (macOS has no parent-death signal) and an exit
// record with Lost set closes the journal.
func NewManager(cfg Config) (*Manager, error) {
	cfg.defaults()
	m := &Manager{cfg: cfg, root: filepath.Join(cfg.Dir, "journal"), sessions: map[string]*Session{}, starting: map[string]*pendingStart{}}
	m.ctx, m.cancel = context.WithCancel(context.Background())
	if err := os.MkdirAll(m.root, 0o700); err != nil {
		return nil, err
	}
	ents, err := os.ReadDir(m.root)
	if err != nil {
		return nil, err
	}
	for _, e := range ents {
		if !e.IsDir() || !sessionID.MatchString(e.Name()) {
			continue
		}
		s, err := m.reopen(e.Name())
		if err != nil {
			cfg.Log.Error("session journal not reopened", "session", e.Name(), "err", err.Error())
			continue
		}
		m.sessions[e.Name()] = s
	}
	return m, nil
}

func (m *Manager) openJournal(dir string) (*journal.Session, *atomic.Bool, error) {
	paused := new(atomic.Bool)
	opt := m.cfg.Journal
	opt.SyncInterval = -1 // the session's group commit owns fsync
	opt.OnPause = paused.Store
	j, err := journal.OpenSession(dir, opt)
	return j, paused, err
}

func (m *Manager) reopen(id string) (*Session, error) {
	dir := filepath.Join(m.root, id)
	mt, err := readMeta(dir)
	if err != nil {
		return nil, err
	}
	j, paused, err := m.openJournal(dir)
	if err != nil {
		return nil, err
	}
	s := newSession(m, id, mt.Mode, mt.Digest, dir, j, paused)
	s.tag, s.startMs = mt.Tag, mt.StartMs
	go s.flushLoop()
	close(s.done)
	if mt.Exited {
		s.exited, s.exit = true, *exitOrLost(mt.Exit)
		return s, nil
	}
	killStale(mt)
	// A kill between journaling the exit and writing meta leaves the real exit as the last record;
	// a second, Lost one would follow an exit the client may already have applied.
	if e, ok := journaledExit(j); ok {
		s.markExited(e)
		return s, nil
	}
	e := proto.ExitPayload{Code: -1, Lost: true, At: s.now()}
	if _, err := s.recordPayload(journal.KindExit, &e); err != nil {
		return nil, errors.Join(err, s.stop())
	}
	s.markExited(e)
	return s, nil
}

// journaledExit returns the exit payload when the journal's newest record is the exit record, gaps
// aside: recovery appends one behind a corrupt tail, and a power loss can leave that in the output
// log after the exit was synced.
func journaledExit(j *journal.Session) (proto.ExitPayload, bool) {
	for seq := j.LastSeq(); seq > 0; seq-- {
		rec, err := readAt(j, seq)
		switch {
		case err != nil:
			return proto.ExitPayload{}, false
		case rec.Kind == journal.KindGap:
			continue
		case rec.Kind != journal.KindExit || rec.Seq != seq:
			return proto.ExitPayload{}, false
		}
		var e proto.ExitPayload
		if proto.Decode(rec.Payload, &e) != nil {
			return proto.ExitPayload{}, false
		}
		return e, true
	}
	return proto.ExitPayload{}, false
}

// readAt returns the first record at or after seq.
func readAt(j *journal.Session, seq uint64) (journal.Record, error) {
	r, err := j.Read(seq)
	if err != nil {
		return journal.Record{}, err
	}
	defer r.Close()
	return r.Next()
}

func exitOrLost(e *proto.ExitPayload) *proto.ExitPayload {
	if e == nil {
		return &proto.ExitPayload{Code: -1, Lost: true}
	}
	return e
}

// killStale ends a process group a dead daemon left behind. A live leader must match the recorded
// start time, which guards against a reused pid. A gone leader (Pdeathsig killed it, and forked
// members outlived it) cannot be a reused pid: the kernel keeps a pid used as a group id taken.
func killStale(mt meta) {
	if mt.Pid <= 0 || mt.StartMs == 0 {
		return
	}
	if p, err := process.NewProcess(int32(mt.Pid)); err == nil {
		if started, err := p.CreateTime(); err != nil || started != mt.StartMs {
			return
		}
	}
	_ = procgroup.Kill(mt.Pid, syscall.SIGKILL)
}

// Create starts a session, or returns the existing one when the id and spec match, so a retried
// spawn never starts a second agent. created reports whether this call started a child.
func (m *Manager) Create(spec proto.SpawnSpec) (s *Session, created bool, err error) {
	if !sessionID.MatchString(spec.Session) {
		return nil, false, ErrBadSession
	}
	if len(spec.Argv) == 0 || (spec.Mode != proto.ModePTY && spec.Mode != proto.ModePipe) {
		return nil, false, ErrBadSpec
	}
	digest := spec.Digest()
	for {
		m.mu.Lock()
		if m.closed {
			m.mu.Unlock()
			return nil, false, ErrClosed
		}
		if cur, ok := m.sessions[spec.Session]; ok {
			m.mu.Unlock()
			if cur.digest != digest {
				return nil, false, ErrSpecConflict
			}
			return cur, false, nil
		}
		if p, ok := m.starting[spec.Session]; ok {
			m.mu.Unlock()
			if p.digest != digest {
				return nil, false, ErrSpecConflict
			}
			<-p.done // then the id is published, or the start failed and this call may retry it
			continue
		}
		break
	}
	p := &pendingStart{digest: digest, done: make(chan struct{})}
	m.starting[spec.Session] = p
	m.mu.Unlock()
	s, err = m.start(spec, digest)
	m.mu.Lock()
	delete(m.starting, spec.Session)
	closed := m.closed
	if err == nil && !closed {
		m.sessions[spec.Session] = s
	}
	m.mu.Unlock()
	close(p.done)
	if err != nil {
		return nil, false, err
	}
	if closed { // Close ran while the child started and did not see it
		_ = s.Kill()
		<-s.Done()
		return nil, false, errors.Join(ErrClosed, s.stop())
	}
	return s, true, nil
}

func (m *Manager) start(spec proto.SpawnSpec, digest string) (*Session, error) {
	dir := filepath.Join(m.root, spec.Session)
	j, paused, err := m.openJournal(dir)
	if err != nil {
		return nil, err
	}
	s := newSession(m, spec.Session, spec.Mode, digest, dir, j, paused)
	s.tag = spec.Tag
	go s.flushLoop()
	fail := func(err error) (*Session, error) { return nil, errors.Join(err, s.remove()) }
	if err := writeMeta(dir, func(mt *meta) { mt.Mode, mt.Digest, mt.Tag = spec.Mode, digest, spec.Tag }); err != nil {
		return fail(err)
	}
	if _, err := s.recordPayload(journal.KindMeta, &proto.MetaPayload{Op: proto.MetaSpawn, Mode: spec.Mode, Cols: spec.Cols, Rows: spec.Rows, Digest: digest, At: s.now()}); err != nil {
		return fail(err)
	}
	c, err := s.launch(spec)
	if err != nil {
		return fail(err)
	}
	var started int64
	if p, err := process.NewProcess(int32(c.pid)); err == nil {
		started, _ = p.CreateTime()
	}
	s.mu.Lock()
	s.proc, s.startMs = c, started
	s.mu.Unlock()
	if err := writeMeta(dir, func(mt *meta) { mt.Pid, mt.StartMs = c.pid, started }); err != nil {
		s.log.Error("session meta write failed", "err", err.Error())
	}
	go s.finish(c)
	return s, nil
}

// Session returns a session by id.
func (m *Manager) Session(id string) (*Session, bool) {
	m.mu.Lock()
	defer m.mu.Unlock()
	s, ok := m.sessions[id]
	return s, ok
}

// List reports every session, ordered by id.
func (m *Manager) List() []proto.SessionInfo {
	m.mu.Lock()
	all := make([]*Session, 0, len(m.sessions))
	for _, s := range m.sessions {
		all = append(all, s)
	}
	m.mu.Unlock()
	out := make([]proto.SessionInfo, 0, len(all))
	for _, s := range all {
		out = append(out, s.Info())
	}
	slices.SortFunc(out, func(a, b proto.SessionInfo) int { return strings.Compare(a.Session, b.Session) })
	return out
}

// Live counts sessions whose child still runs.
func (m *Manager) Live() int {
	n := 0
	for _, i := range m.List() {
		if i.Running {
			n++
		}
	}
	return n
}

// Remove deletes an exited session and its journal. The desktop calls it after it applied the exit.
func (m *Manager) Remove(id string) error {
	m.mu.Lock()
	s, ok := m.sessions[id]
	if !ok {
		m.mu.Unlock()
		return ErrNoSession
	}
	if s.Info().Running {
		m.mu.Unlock()
		return ErrRunning
	}
	delete(m.sessions, id)
	m.mu.Unlock()
	<-s.Done() // the exit meta write is the last thing the session does; removing earlier races it
	return s.remove()
}

// Close ends every child, waits for their exit records and closes the journals. A daemon that
// holds sessions is not closed on purpose: a clean idle exit has none, and a signal kills agents
// anyway.
func (m *Manager) Close() error {
	m.mu.Lock()
	if m.closed {
		m.mu.Unlock()
		return nil
	}
	m.closed = true
	all := make([]*Session, 0, len(m.sessions))
	for _, s := range m.sessions {
		all = append(all, s)
	}
	pending := make([]*pendingStart, 0, len(m.starting))
	for _, p := range m.starting {
		pending = append(pending, p)
	}
	m.mu.Unlock()
	for _, s := range all {
		_ = s.Kill()
	}
	// A session whose journal write waits on a full disk cannot finish: cancelling ends that
	// wait, so its output counts as lost and the exit record can land.
	if !awaitEnded(all, m.cfg.DrainGrace+time.Second) {
		m.cancel()
		awaitEnded(all, 0)
	}
	var err error
	for _, s := range all {
		err = errors.Join(err, s.stop())
	}
	m.cancel() // frees a start blocked on a full disk
	for _, p := range pending {
		<-p.done
	}
	return err
}

// awaitEnded waits until every session's child ended and its exit record is in. d 0 waits
// without limit; otherwise it returns false once d passed with some still running.
func awaitEnded(all []*Session, d time.Duration) bool {
	var timeout <-chan time.Time
	if d > 0 {
		t := time.NewTimer(d)
		defer t.Stop()
		timeout = t.C
	}
	for _, s := range all {
		select {
		case <-s.done:
		case <-timeout:
			return false
		}
	}
	return true
}

// StopAll hangs up every running session's process group, kills the groups still alive after
// grace, waits for their exit records and returns the ids it stopped, sorted. A session spawned
// while this runs is not in the snapshot and keeps running; the desktop stops launches first.
func (m *Manager) StopAll(grace time.Duration) []string {
	m.mu.Lock()
	var run []*Session
	for _, s := range m.sessions {
		if s.Info().Running {
			run = append(run, s)
		}
	}
	m.mu.Unlock()
	ids := make([]string, 0, len(run))
	for _, s := range run {
		ids = append(ids, s.id)
		_ = s.Signal(syscall.SIGHUP)
	}
	slices.Sort(ids)
	if awaitEnded(run, grace) {
		return ids
	}
	for _, s := range run {
		_ = s.Kill()
	}
	awaitEnded(run, m.cfg.DrainGrace+time.Second)
	return ids
}
