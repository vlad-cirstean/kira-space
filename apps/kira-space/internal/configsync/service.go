// Package configsync pulls shared config files from one git repository into <home>/config; Kira
// never pushes.
package configsync

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/cenkalti/backoff/v5"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// ValidateFunc runs a module's own decoder over shared text; "" when valid, else a message without
// values.
type ValidateFunc func(file string, data []byte) string

// AuthFunc runs fn with the git env routing credential prompts to windowKey's window.
type AuthFunc func(ctx context.Context, windowKey string, fn func(env []string) error) error

type Options struct {
	Home    string
	Runner  gitclient.Runner
	GitPath func(ctx context.Context) (string, error)
	// Auth serves explicit fetches only; a background fetch never prompts.
	Auth     AuthFunc
	Validate map[string]ValidateFunc
	// Repos is the repos module's config side; nil leaves the module inert.
	Repos       RepoFiles
	SecretUnset func(module, name string) bool
	Emit        func(Status)
	Now         func() time.Time
	// Write puts a config file on disk during an apply; tests replace it to inject a failure.
	Write      func(path string, data []byte) error
	StartDelay time.Duration
}

type ModuleInfo struct {
	Name        string   `json:"name"`
	Mode        string   `json:"mode"`
	Modes       []string `json:"modes"`
	Units       int      `json:"units"`
	Deactivated int      `json:"deactivated"`
}

type Status struct {
	Configured   bool         `json:"configured"`
	URL          string       `json:"url"`
	Branch       string       `json:"branch"`
	FetchMinutes int          `json:"fetchMinutes"`
	Fetched      string       `json:"fetched"`
	Applied      string       `json:"applied"`
	FetchedAt    string       `json:"fetchedAt"`
	AppliedAt    string       `json:"appliedAt"`
	Fetching     bool         `json:"fetching"`
	Problem      *Problem     `json:"problem"`
	Changes      int          `json:"changes"`
	Available    bool         `json:"available"`
	ShowToast    bool         `json:"showToast"`
	Modules      []ModuleInfo `json:"modules"`
}

type ErrKind int

const (
	ErrBadRequest ErrKind = iota
	ErrNotFound
	ErrConflict
	ErrInternal
)

type Error struct {
	Kind   ErrKind
	Key    string
	Params map[string]string
	Cause  error
}

func (e *Error) Error() string {
	if e.Cause != nil {
		return e.Key + ": " + e.Cause.Error()
	}
	return e.Key
}

func (e *Error) Unwrap() error { return e.Cause }

func errf(kind ErrKind, key string) *Error { return &Error{Kind: kind, Key: key} }

func internal(err error) *Error {
	return &Error{Kind: ErrInternal, Key: "backend.space.configSync.internal.body", Cause: err}
}

const (
	previewTTL      = 10 * time.Minute
	fetchTimeout    = 2 * time.Minute
	promptTimeout   = prompts.AnswerWait
	maxSessions     = 8
	backoffCap      = 60 * time.Minute
	defaultStartLag = time.Minute
	keepBackups     = 10
)

type moduleCount struct{ units, deactivated int }

type session struct {
	token   string
	expires time.Time
	plan    *plan
}

type Service struct {
	o      Options
	mirror *mirror

	// opMu serializes everything that reads or writes config files and .sync.
	opMu sync.Mutex
	// mu guards the fields below; held only briefly.
	mu          sync.Mutex
	loaded      bool
	set         Settings
	st          State
	changes     int
	counts      map[string]moduleCount
	fetching    bool
	sessions    map[string]*session
	interrupted bool

	fetchMu sync.Mutex

	// refreshMu guards the coalescing flags of RefreshAsync.
	refreshMu     sync.Mutex
	refreshing    bool
	refreshQueued bool
	// refreshRun is one refresh pass; a field so a test can count passes.
	refreshRun func()

	timerMu sync.Mutex
	timer   *time.Timer
	bo      *backoff.ExponentialBackOff
	closed  bool
	ctx     context.Context
	cancel  context.CancelFunc
}

// HostWrite is the default Options.Write.
func HostWrite(path string, data []byte) error {
	return fileservice.Host().WriteFile(path, data, 0o644)
}

func New(o Options) *Service {
	if o.Now == nil {
		o.Now = time.Now
	}
	if o.Write == nil {
		o.Write = HostWrite
	}
	if o.StartDelay <= 0 {
		o.StartDelay = defaultStartLag
	}
	ctx, cancel := context.WithCancel(context.Background())
	s := &Service{
		o: o, ctx: ctx, cancel: cancel, counts: map[string]moduleCount{}, sessions: map[string]*session{},
		mirror: &mirror{dir: filepath.Join(syncDir(o.Home), mirrorDir), runner: o.Runner, gitPath: o.GitPath},
	}
	s.refreshRun = s.refreshOnce
	return s
}

func (s *Service) now() time.Time { return s.o.Now() }

// load reads settings and state once. mu is held.
func (s *Service) load() error {
	if s.loaded {
		return nil
	}
	set, err := loadSettings(s.o.Home)
	if err != nil {
		s.set, s.st = Settings{}, State{Problem: &Problem{Kind: ProblemSettings, Message: err.Error()}}
		s.loaded = true
		return err
	}
	s.set, s.st, s.loaded = set, loadState(s.o.Home), true
	return nil
}

func (s *Service) Start() {
	s.opMu.Lock()
	s.mu.Lock()
	_ = s.load()
	configured := s.set.Repo != nil
	s.mu.Unlock()
	s.checkJournal()
	if configured {
		s.refreshLocked(s.ctx)
	}
	s.opMu.Unlock()
	if configured {
		s.arm(s.o.StartDelay)
	}
}

func (s *Service) Stop() {
	s.timerMu.Lock()
	s.closed = true
	if s.timer != nil {
		s.timer.Stop()
	}
	s.timerMu.Unlock()
	s.cancel()
}

// statusLocked builds the status. mu is held.
func (s *Service) statusLocked() Status {
	st := Status{Problem: s.st.Problem, Fetching: s.fetching, Modules: []ModuleInfo{}}
	if s.interrupted {
		st.Problem = &Problem{Kind: ProblemInterrupted, Message: i18n.T("backend.space.configSync.interrupted.body", nil)}
	}
	if s.set.Repo == nil {
		return st
	}
	st.Configured, st.URL, st.Branch, st.FetchMinutes = true, s.set.Repo.URL, s.set.branch(), s.set.minutes()
	st.Fetched, st.Applied, st.FetchedAt, st.AppliedAt = s.st.Fetched, s.st.Applied, s.st.FetchedAt, s.st.AppliedAt
	st.Changes = s.changes
	st.Available = s.st.Fetched != "" && s.st.Fetched != s.st.Applied && s.changes > 0 && (s.st.Problem == nil || s.st.Problem.Kind != ProblemManifest)
	st.ShowToast = st.Available && s.st.Dismissed != s.st.Fetched
	for _, m := range syncModules {
		if !slices.Contains(s.st.Manifest, m) {
			continue
		}
		c := s.counts[m]
		st.Modules = append(st.Modules, ModuleInfo{Name: m, Mode: s.set.mode(m), Modes: modesOf(m), Units: c.units, Deactivated: c.deactivated})
	}
	return st
}

func (s *Service) Status() Status {
	s.mu.Lock()
	defer s.mu.Unlock()
	_ = s.load()
	return s.statusLocked()
}

func (s *Service) emit() {
	if s.o.Emit != nil {
		s.o.Emit(s.Status())
	}
}

func (s *Service) refreshLocked(ctx context.Context) {
	s.mu.Lock()
	set, fetched := s.set, s.st.Fetched
	s.mu.Unlock()
	if fetched == "" || set.Repo == nil {
		return
	}
	tree, se := s.mirror.readTree(ctx, fetched)
	if se != nil {
		s.setProblem(se.problem())
		return
	}
	p, err := s.buildPlan(ctx, tree, set)
	if err != nil {
		s.setProblem(&Problem{Kind: ProblemGit, Message: err.Error()})
		return
	}
	counts := map[string]moduleCount{}
	for _, r := range p.rows() {
		c := counts[r.Module]
		c.units++
		if r.Deactivated {
			c.deactivated++
		}
		counts[r.Module] = c
	}
	s.mu.Lock()
	s.changes, s.counts, s.st.Manifest = p.changes(), counts, tree.modules
	_ = saveState(s.o.Home, s.st)
	s.mu.Unlock()
}

func (s *Service) setProblem(p *Problem) {
	s.mu.Lock()
	s.st.Problem = p
	if p != nil && p.Kind == ProblemManifest {
		s.changes = 0
	}
	_ = saveState(s.o.Home, s.st)
	s.mu.Unlock()
}

// SetRepo stores the repository, forgets the previous one's mirror and state, and fetches.
func (s *Service) SetRepo(ctx context.Context, url, branch, windowKey string) (Status, error) {
	url = strings.TrimSpace(url)
	if branch = strings.TrimSpace(branch); branch == "" {
		branch = defaultBranch
	}
	if validRepoURL(url) != nil {
		return Status{}, errf(ErrBadRequest, "backend.space.configSync.url.invalid.body")
	}
	if !validBranch(branch) {
		return Status{}, errf(ErrBadRequest, "backend.space.configSync.branch.invalid.body")
	}
	s.fetchMu.Lock()
	s.opMu.Lock()
	s.mu.Lock()
	_ = s.load()
	same := s.set.Repo != nil && s.set.Repo.URL == url && s.set.branch() == branch
	if !same {
		if err := fileservice.Host().RemoveAll(syncDir(s.o.Home)); err != nil {
			s.mu.Unlock()
			s.opMu.Unlock()
			s.fetchMu.Unlock()
			return Status{}, internal(err)
		}
		s.set = Settings{Repo: &Repo{URL: url, Branch: branch}}
		s.st, s.changes, s.counts, s.sessions = State{}, 0, map[string]moduleCount{}, map[string]*session{}
		if err := saveSettings(s.o.Home, s.set); err != nil {
			s.mu.Unlock()
			s.opMu.Unlock()
			s.fetchMu.Unlock()
			return Status{}, internal(err)
		}
	}
	s.mu.Unlock()
	s.opMu.Unlock()
	s.fetchMu.Unlock()
	return s.FetchNow(ctx, windowKey)
}

// RemoveRepo deletes mirror, base, state and settings; applied files stay local.
func (s *Service) RemoveRepo() (Status, error) {
	s.fetchMu.Lock()
	defer s.fetchMu.Unlock()
	s.opMu.Lock()
	defer s.opMu.Unlock()
	s.timerMu.Lock()
	if s.timer != nil {
		s.timer.Stop()
	}
	s.timerMu.Unlock()
	s.mu.Lock()
	if err := fileservice.Host().RemoveAll(syncDir(s.o.Home)); err != nil {
		s.mu.Unlock()
		return Status{}, internal(err)
	}
	s.set, s.st, s.changes, s.counts, s.sessions, s.loaded = Settings{}, State{}, 0, map[string]moduleCount{}, map[string]*session{}, true
	st := s.statusLocked()
	s.mu.Unlock()
	if s.o.Emit != nil {
		s.o.Emit(st)
	}
	return st, nil
}

func (s *Service) mutate(fn func(*Settings) *Error) (Status, error) {
	s.opMu.Lock()
	s.mu.Lock()
	_ = s.load()
	if s.set.Repo == nil {
		s.mu.Unlock()
		s.opMu.Unlock()
		return Status{}, errf(ErrNotFound, "backend.space.configSync.notConfigured.body")
	}
	next := s.set
	next.Modules = cloneMap(next.Modules)
	next.Deactivated = cloneLists(next.Deactivated)
	if e := fn(&next); e != nil {
		s.mu.Unlock()
		s.opMu.Unlock()
		return Status{}, e
	}
	if err := saveSettings(s.o.Home, next); err != nil {
		s.mu.Unlock()
		s.opMu.Unlock()
		return Status{}, internal(err)
	}
	s.set, s.sessions = next, map[string]*session{}
	s.mu.Unlock()
	s.refreshLocked(s.ctx)
	s.opMu.Unlock()
	s.emit()
	return s.Status(), nil
}

func cloneMap(m map[string]string) map[string]string {
	out := make(map[string]string, len(m)+1)
	for k, v := range m {
		out[k] = v
	}
	return out
}

func cloneLists(m map[string][]string) map[string][]string {
	out := make(map[string][]string, len(m)+1)
	for k, v := range m {
		out[k] = slices.Clone(v)
	}
	return out
}

// SetFetchMinutes sets the background interval: 0 is off, else 5 to 1440.
func (s *Service) SetFetchMinutes(n int) (Status, error) {
	if n != 0 && (n < minFetchMinutes || n > 1440) {
		return Status{}, errf(ErrBadRequest, "backend.space.configSync.interval.invalid.body")
	}
	st, err := s.mutate(func(set *Settings) *Error { set.FetchMinutes = &n; return nil })
	if err == nil {
		if n == 0 {
			s.disarm()
		} else {
			s.arm(time.Duration(n) * time.Minute)
		}
	}
	return st, err
}

func (s *Service) SetMode(module, mode string) (Status, error) {
	if !validMode(module, mode) {
		return Status{}, errf(ErrBadRequest, "backend.space.configSync.mode.invalid.body")
	}
	return s.mutate(func(set *Settings) *Error { set.Modules[module] = mode; return nil })
}

// SetDeactivated marks a shared unit (file, or file#entry) as never applied here, or clears it.
func (s *Service) SetDeactivated(module, unit string, off bool) (Status, error) {
	file, _, _ := strings.Cut(unit, "#")
	if !slices.Contains(syncModules, module) || !syncableFile(module, file) {
		return Status{}, errf(ErrBadRequest, "backend.space.configSync.unit.invalid.body")
	}
	return s.mutate(func(set *Settings) *Error {
		list := slices.DeleteFunc(set.Deactivated[module], func(u string) bool { return u == unit })
		if off {
			list = append(list, unit)
		}
		if set.Deactivated == nil {
			set.Deactivated = map[string][]string{}
		}
		set.Deactivated[module] = list
		return nil
	})
}

// Dismiss hides the toast for commit sha until the next new commit.
func (s *Service) Dismiss(sha string) (Status, error) {
	s.mu.Lock()
	_ = s.load()
	if s.set.Repo == nil {
		s.mu.Unlock()
		return Status{}, errf(ErrNotFound, "backend.space.configSync.notConfigured.body")
	}
	s.st.Dismissed = sha
	err := saveState(s.o.Home, s.st)
	s.mu.Unlock()
	if err != nil {
		return Status{}, internal(err)
	}
	s.emit()
	return s.Status(), nil
}

func randomToken() (string, error) {
	b := make([]byte, 16)
	if _, err := rand.Read(b); err != nil {
		return "", err
	}
	return hex.EncodeToString(b), nil
}

func modeOf(path, fallback string) os.FileMode {
	for _, p := range []string{path, fallback} {
		if p == "" {
			continue
		}
		if fi, err := fileservice.Host().Stat(p); err == nil {
			return fi.Mode.Perm()
		}
	}
	return 0o644
}

func (s *Service) checkJournal() bool {
	_, err := fileservice.Host().Stat(s.journalPath())
	s.mu.Lock()
	s.interrupted = err == nil
	s.mu.Unlock()
	return err == nil
}

// RefreshAsync recomputes the change count after registered repositories moved; it never blocks.
func (s *Service) RefreshAsync() {
	if s == nil {
		return
	}
	s.refreshMu.Lock()
	defer s.refreshMu.Unlock()
	if s.refreshing {
		s.refreshQueued = true
		return
	}
	s.refreshing = true
	go s.refreshLoop()
}

// refreshLoop collapses calls arriving during a refresh into one follow-up: at most two plans per
// burst.
func (s *Service) refreshLoop() {
	for {
		s.refreshMu.Lock()
		s.refreshQueued = false
		s.refreshMu.Unlock()
		s.refreshRun()
		s.refreshMu.Lock()
		if !s.refreshQueued {
			s.refreshing = false
			s.refreshMu.Unlock()
			return
		}
		s.refreshMu.Unlock()
	}
}

func (s *Service) refreshOnce() {
	s.opMu.Lock()
	defer s.opMu.Unlock()
	if s.ctx.Err() != nil {
		return
	}
	s.mu.Lock()
	_ = s.load()
	configured := s.set.Repo != nil
	s.mu.Unlock()
	if !configured || s.checkJournal() {
		return
	}
	s.refreshLocked(s.ctx)
	s.emit()
}

// RepoSharedText is repoID's shared repos file: its https origin plus shared settings keys; a
// repository without a single origin has nothing to bind by.
func (s *Service) RepoSharedText(ctx context.Context, repoID string) (string, error) {
	if s.o.Repos == nil {
		return "", errf(ErrNotFound, "backend.space.configSync.repo.notFound.body")
	}
	repoID = gitpath.CleanNFC(repoID) // target ids are repocfg.Key forms
	known := slices.ContainsFunc(s.o.Repos.Targets(), func(t RepoTarget) bool { return t.RepoID == repoID })
	if !known {
		return "", errf(ErrNotFound, "backend.space.configSync.repo.notFound.body")
	}
	st, err := s.originsOf(ctx, repoID)
	if err != nil {
		return "", internal(err)
	}
	if !st.single {
		return "", errf(ErrBadRequest, "backend.space.configSync.repoSync.noOrigin.body")
	}
	text, err := s.o.Repos.SharedText(repoID, "https://"+st.keys[0])
	if err != nil {
		return "", internal(err)
	}
	// Same gate as the import side: the user commits this text to a shared repository.
	if at, hit := sharedCredentialAt(text); hit {
		return "", &Error{Kind: ErrBadRequest, Key: "backend.space.configSync.gate.literalCredential.body", Params: map[string]string{"at": at}}
	}
	return string(text), nil
}
