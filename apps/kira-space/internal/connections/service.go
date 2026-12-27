// Package connections is the connection lifecycle service: CRUD, in-memory state map,
// connect/disconnect, in-flight dedupe.
package connections

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"reflect"
	"sort"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/preconnect"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/notify"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// Backend is the adapter lifecycle slice this service calls; *adapterhost.Router satisfies it,
// tests use a fake.
type Backend interface {
	// Connect resolves cfg.Kind to a live adapter and returns the connected-state data.
	Connect(ctx context.Context, cfg model.ResolvedConnectionConfig) (ConnectResult, error)
	// Test probes cfg without registering a live adapter: connect, read server version, disconnect;
	// Service.Test wraps its error.
	Test(ctx context.Context, cfg model.ResolvedConnectionConfig) (serverVersion string, err error)
	// Disconnect is fire-and-forget at every call site, so it stays that shape.
	Disconnect(ctx context.Context, connectionID string) error
	// SetThrottle installs (perSec > 0) or clears (perSec == 0) connectionID's command rate limit.
	SetThrottle(connectionID string, perSec float64)
	// RunPreconnect runs the pre-connect wait as a `preconnect` op so the Operations panel shows
	// script and timer; connectionID is nil for a dialog Test.
	RunPreconnect(ctx context.Context, connectionID *string, command string, delay time.Duration, run func(context.Context) error) error
}

// ConnectResult is what attemptConnect reads; Caps stays untyped, an adapters.Caps or raw JSON.
type ConnectResult struct {
	ServerVersion string
	Caps          any
}

// TestResult is the JSON Service.Test builds from Backend.Test's return.
type TestResult struct {
	OK            bool    `json:"ok"`
	ServerVersion *string `json:"serverVersion,omitempty"`
	Error         *string `json:"error,omitempty"`
}

// RevealResult never throws: Outcome (revealed, cancelled, confirmation-required, error) is the
// discriminant the renderer switches on.
type RevealResult struct {
	Password *string `json:"password"`
	// URI is the decrypted connection URI of a URI-mode connection; Password is nil then.
	URI     *string `json:"uri"`
	Error   *string `json:"error"`
	Outcome string  `json:"outcome"`
}

const (
	revealOutcomeRevealed             = "revealed"
	revealOutcomeCancelled            = "cancelled"
	revealOutcomeConfirmationRequired = "confirmation-required"
	revealOutcomeError                = "error"
)

// revealReason is LAContext's localizedReason; macOS prefixes it with the app name and "is trying
// to".
const (
	revealReason    = "reveal a saved connection password."
	revealURIReason = "reveal a saved connection URI."
)

// Authorizer is the reveal gate (localauth.Authorizer); an interface so tests inject outcomes.
type Authorizer interface {
	Authorize(reason string, confirmed bool) (localauth.Outcome, error)
}

// Deps is everything the service needs from the rest of the app.
type Deps struct {
	// Conns reads the projected rows; only connfiles writes them.
	Conns *repos.ConnectionsRepo
	// Files is the connections folder: the source of every connection's config and secret refs.
	Files      *connfiles.Loader
	Metadata   *repos.MetadataCacheRepo
	Auth       Authorizer
	Backend    Backend
	Preconnect *preconnect.Supervisor
	// Prompts takes the upgrade notices; nil drops them.
	Prompts prompts.Sink
}

// attempt is one in-flight Connect(id) shared per id; cancel lets Disconnect/Remove abort it so it
// cannot resurrect a removed row.
type attempt struct {
	done   chan struct{}
	state  model.ConnectionState
	err    error
	cancel context.CancelFunc
}

// teardown counts Disconnect/Remove calls tearing one id down; done closes when the last ends.
type teardown struct {
	n    int
	done chan struct{}
	// joined: another teardown shares this slot and owns the final state.
	joined bool
}

// Service owns connection state, connects and teardown.
type Service struct {
	deps Deps

	mu       sync.Mutex
	states   map[string]model.ConnectionState
	inFlight map[string]*attempt
	// tearing holds one entry per id while Disconnect/Remove aborts and tears it down.
	tearing map[string]*teardown
	// tests holds dialog Test runs in progress; Shutdown cancels and waits for them, as
	// Preconnect.StopAll misses an unstarted script.
	tests map[*attempt]struct{}
	// closed is set once by Shutdown: later Connects refuse rather than race StopAll's snapshot.
	closed bool
	// emitMu makes store-then-emit one step, so racing emits reach subscribers in write order;
	// subscribers never re-enter emitState.
	emitMu sync.Mutex

	stateChanged        notify.Emitter[model.ConnectionState]
	metadataInvalidated notify.Emitter[string]
	listChanged         notify.Emitter[[]model.ConnectionSummary]

	// noticeMu orders syncNotices; noticed holds the ids with an open upgrade notice.
	noticeMu sync.Mutex
	noticed  map[string]bool
}

func New(d Deps) *Service {
	return &Service{
		deps:     d,
		states:   make(map[string]model.ConnectionState),
		inFlight: make(map[string]*attempt),
		tearing:  make(map[string]*teardown),
		tests:    make(map[*attempt]struct{}),
	}
}

// Start wires the preconnect exit handler; split from New so app wiring controls order and tests
// attach first.
func (s *Service) Start() {
	s.deps.Preconnect.OnExit(s.onPreconnectExit)
}

// Shutdown refuses new Connects, cancels and waits for in-flight attempts, then kills live
// pre-connect processes, since StopAll sees only tracked entries.
func (s *Service) Shutdown() {
	s.mu.Lock()
	s.closed = true
	attempts := make([]*attempt, 0, len(s.inFlight)+len(s.tests))
	for _, a := range s.inFlight {
		attempts = append(attempts, a)
	}
	for a := range s.tests {
		attempts = append(attempts, a)
	}
	s.mu.Unlock()

	for _, a := range attempts {
		a.cancel()
	}
	for _, a := range attempts {
		<-a.done
	}

	s.deps.Preconnect.StopAll()
}

// onPreconnectExit: an exit while armed cuts the connection off, so disconnect the adapter
// best-effort and surface why.
func (s *Service) onPreconnectExit(exit preconnect.Exit) {
	// The disconnect runs on its own goroutine so it never blocks the shared exit-emitter
	// goroutine.
	go func() {
		_ = s.deps.Backend.Disconnect(context.Background(), exit.ConnectionID)
	}()

	detail := "(exit unknown)"
	if exit.Code != nil {
		detail = fmt.Sprintf("(exit %d)", *exit.Code)
	}
	if exit.Signal != "" {
		detail = fmt.Sprintf("(signal %s)", exit.Signal)
	}
	tail := ""
	if exit.LastStderr != nil && *exit.LastStderr != "" {
		tail = ": " + *exit.LastStderr
	}
	msg := i18n.T("backend.studio.connection.preconnectExit.error", map[string]string{"detail": detail, "tail": tail})
	s.emitState(model.ConnectionState{ConnectionID: exit.ConnectionID, Status: "error", Error: &msg, Since: nowMillis()})
}

func nowMillis() int64 { return time.Now().UnixMilli() }

// errorMessage extracts the human message from an *ipcerr.Error or any error.
func errorMessage(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Message
	}
	return err.Error()
}

func (s *Service) emitState(state model.ConnectionState) {
	s.emitMu.Lock()
	defer s.emitMu.Unlock()
	s.mu.Lock()
	s.states[state.ConnectionID] = state
	s.mu.Unlock()
	s.stateChanged.Emit(state)
}

// emitListChanged broadcasts the list synchronously after a mutation; failure is swallowed so a
// successful mutation never errors.
func (s *Service) emitListChanged() {
	list, err := s.deps.Conns.List()
	if err != nil {
		return
	}
	s.syncNotices(list)
	s.listChanged.Emit(list)
}

func (s *Service) List() ([]model.ConnectionSummary, error) {
	list, err := s.deps.Conns.List()
	if err != nil {
		return nil, ipcerr.Wrap(err)
	}
	return list, nil
}

// Create writes a new connection file; the secret is stored first, so a missing keychain leaves
// nothing behind.
func (s *Service) Create(in Input) (model.ConnectionSummary, error) {
	in = in.normalized()
	if err := in.Validate(); err != nil {
		return model.ConnectionSummary{}, err
	}
	in.Name = strings.TrimSpace(in.Name)
	base := connfiles.Slug(in.Name)
	for attempt := 0; ; attempt++ {
		stem := s.deps.Files.FreeStem(base)
		id, err := s.createAt(stem, in)
		if errors.Is(err, connfiles.ErrExists) && attempt < 3 {
			continue
		}
		if err != nil {
			return model.ConnectionSummary{}, err
		}
		return s.get(id)
	}
}

func (s *Service) createAt(stem string, in Input) (string, error) {
	kind, secret := "", ""
	switch {
	case in.Mode == "uri":
		kind, secret = connfiles.KindURI, foldPassword(*in.URI, in.Password)
	case in.Password != nil && *in.Password != "":
		kind, secret = connfiles.KindPassword, *in.Password
	}
	name := stem + "." + kind
	if kind != "" {
		if err := s.deps.Files.PutNewSecret(kind, name, secret); err != nil {
			if errors.Is(err, connfiles.ErrSecretExists) {
				return "", connfiles.ErrExists
			}
			return "", ipcerr.Wrap(err)
		}
	}
	id, err := s.deps.Files.CreateAt(stem, in.file(stem))
	if err != nil {
		if kind != "" {
			_ = s.deps.Files.DeleteSecret(kind, name)
		}
		return "", connfiles.IPCError(err)
	}
	return id, nil
}

func (s *Service) get(id string) (model.ConnectionSummary, error) {
	row, err := s.deps.Conns.Get(id)
	if err != nil {
		return model.ConnectionSummary{}, ipcerr.Wrap(err)
	}
	if row == nil {
		return model.ConnectionSummary{}, errConnectionNotFound()
	}
	return *row, nil
}

func errURIRequired() *ipcerr.Error {
	return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.connection.uriRequired.body", nil)
}

func errConnectionNotFound() *ipcerr.Error {
	return ipcerr.T(ipcerr.CodeNotFound, "backend.studio.connection.notFound.body", nil)
}

// Duplicate copies the connection's file under a free name, with its own secret copies.
func (s *Service) Duplicate(id string) (model.ConnectionSummary, error) {
	existing, err := s.get(id)
	if err != nil {
		return model.ConnectionSummary{}, err
	}
	newID, err := s.deps.Files.Duplicate(id, duplicateName(existing.Name))
	if err != nil {
		return model.ConnectionSummary{}, connfiles.IPCError(err)
	}
	return s.get(newID)
}

// Remove deletes the connection's file; Removed tears the connection down before the load forgets
// the row.
func (s *Service) Remove(id string) error {
	if err := s.deps.Files.Delete(id); err != nil {
		return connfiles.IPCError(err)
	}
	return nil
}

// Removed is the loader's OnForget hook: abort a racing Connect, drop the live adapter and sidecar,
// forget the state.
func (s *Service) Removed(id string) {
	defer s.beginTeardown(id)()
	s.abortInFlight(id)
	current := s.StateOf(id)
	if current.Status == "connected" || current.Status == "connecting" {
		_ = s.deps.Backend.Disconnect(context.Background(), id)
	}
	s.deps.Preconnect.Stop(id)
	s.mu.Lock()
	delete(s.states, id)
	s.mu.Unlock()
}

// ConfigChanged is the OnChange hook: destination, secret-ref or read-only changes reconnect;
// throttle changes apply live.
func (s *Service) ConfigChanged(ch connfiles.Changes) {
	for _, c := range ch.Items {
		if c.Old == nil || c.New == nil {
			continue
		}
		live := s.StateOf(c.ID).Status == "connected" || s.connecting(c.ID)
		switch {
		case live && (!destinationUnchanged(*c.Old, *c.New) || c.Old.ReadOnly != c.New.ReadOnly):
			s.reconnect(c.ID)
		case s.StateOf(c.ID).Status == "connected" && c.Old.ThrottlePerSec != c.New.ThrottlePerSec:
			s.deps.Backend.SetThrottle(c.ID, c.New.ThrottlePerSec)
		}
	}
	s.emitListChanged()
}

// reconnect runs async so the noticing load never waits on a pre-connect script.
func (s *Service) reconnect(id string) {
	go func() {
		if _, err := s.Disconnect(id); err != nil {
			slog.Warn("disconnect before reconnect failed", "scope", "connections", "id", id, "err", err)
		}
		if _, err := s.Connect(id); err != nil {
			slog.Warn("reconnect after file change failed", "scope", "connections", "id", id, "err", err)
		}
	}()
}

// UpdateCredentials edits the username and reseals the password under the file's secret; nil leaves
// a field alone.
func (s *Service) UpdateCredentials(id string, username, password *string) error {
	rec, ok := s.deps.Files.RecordOf(id)
	if !ok {
		return errConnectionNotFound()
	}
	if rec.File.EffectiveMode() == connfiles.ModeURI {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.studio.connection.passwordInUri.body", nil)
	}
	var sets []configfs.NodeSet
	fileDiff := false // ConfigChanged sees the change and reconnects
	if username != nil {
		sets = append(sets, configfs.NodeSet{Path: []string{"username"}, Value: *username})
		fileDiff = *username != rec.File.Username
	}
	passwordChanged := password != nil && *password != ""
	if passwordChanged {
		name := connfiles.SecretName(rec.File.Password)
		if name == "" {
			var err error
			if name, err = s.putFreshPassword(rec.Stem, *password); err != nil {
				return ipcerr.Wrap(err)
			}
			sets = append(sets, configfs.NodeSet{Path: []string{"password"}, Value: connfiles.RefOf(name)})
			fileDiff = true
		} else if err := s.deps.Files.PutSecret(connfiles.KindPassword, name, *password); err != nil {
			return ipcerr.Wrap(err)
		}
	}
	if len(sets) > 0 {
		if err := s.deps.Files.Patch(id, sets...); err != nil {
			return connfiles.IPCError(err)
		}
	}
	if passwordChanged && !fileDiff && (s.StateOf(id).Status == "connected" || s.connecting(id)) {
		s.reconnect(id)
	}
	return nil
}

// putFreshPassword seals password under the first unused <stem>.password, <stem>-2.password ...
func (s *Service) putFreshPassword(stem, password string) (string, error) {
	for n := 1; ; n++ {
		base := stem
		if n > 1 {
			base = fmt.Sprintf("%s-%d", stem, n)
		}
		name := base + "." + connfiles.KindPassword
		err := s.deps.Files.PutNewSecret(connfiles.KindPassword, name, password)
		if !errors.Is(err, connfiles.ErrSecretExists) {
			return name, err
		}
	}
}

// Reorder persists the sidebar drag order; an id deleted in another window fails it.
func (s *Service) Reorder(ids []string) ([]model.ConnectionSummary, error) {
	if len(ids) == 0 {
		return nil, ipcerr.Required("ids")
	}
	seen := make(map[string]bool, len(ids))
	for _, id := range ids {
		if seen[id] {
			return nil, ipcerr.Contract("ids must be unique")
		}
		seen[id] = true
	}
	if err := s.deps.Conns.Reorder(ids); err != nil {
		return nil, ipcerr.Wrap(err)
	}
	s.emitListChanged()
	return s.List()
}

// Reveal never errors: failures return an Outcome, since the edit dialog has no error handling.
func (s *Service) Reveal(id string, confirmed bool) RevealResult {
	rec, ok := s.deps.Files.RecordOf(id)
	if !ok {
		msg := errorMessage(errConnectionNotFound())
		return RevealResult{Outcome: revealOutcomeError, Error: &msg}
	}
	uriMode := rec.File.EffectiveMode() == connfiles.ModeURI
	reason, kind, ref := revealReason, connfiles.KindPassword, rec.File.Password
	if uriMode {
		reason, kind, ref = revealURIReason, connfiles.KindURI, rec.File.URI
	}
	fetch := func() (*string, error) {
		v, err := openSecret(s.deps.Files, kind, ref)
		if errors.Is(err, configfs.ErrSecretMissing) {
			return nil, nil
		}
		return v, err
	}
	outcome, value, err := localauth.Gated(s.deps.Auth.Authorize, reason, confirmed, fetch)
	switch outcome {
	case localauth.GateAuthError:
		msg := errorMessage(err)
		slog.Warn("local authentication errored before reveal", "scope", "connections", "id", id, "err", msg)
		return RevealResult{Outcome: revealOutcomeError, Error: &msg}
	case localauth.GateCancelled:
		// A deliberate cancel gets no message.
		return RevealResult{Outcome: revealOutcomeCancelled}
	case localauth.GateConfirmationRequired:
		return RevealResult{Outcome: revealOutcomeConfirmationRequired}
	case localauth.GateFetchError:
		msg := errorMessage(err)
		slog.Warn("secret reveal failed", "scope", "connections", "id", id, "err", msg)
		return RevealResult{Outcome: revealOutcomeError, Error: &msg}
	}
	slog.Info("secret revealed", "scope", "connections", "id", id)
	if uriMode {
		return RevealResult{Outcome: revealOutcomeRevealed, URI: value}
	}
	return RevealResult{Outcome: revealOutcomeRevealed, Password: value}
}

// destinationUnchanged reports whether a file edit keeps the same place, route and secret refs;
// fields zeroExemptFields omits are gated by default.
func destinationUnchanged(a, b connfiles.File) bool {
	fa, fb := a.Fields(), b.Fields()
	zeroExemptFields(&fa)
	zeroExemptFields(&fb)
	return reflect.DeepEqual(fa, fb) && a.Password == b.Password && a.URI == b.URI
}

// zeroExemptFields clears ConnectionFields that never change what a connection connects to, so a
// throttle edit still tests with the stored password.
func zeroExemptFields(f *model.ConnectionFields) {
	f.Name = ""
	f.Color = ""
	f.ReadOnly = false
	f.AutoExplain = false
	f.ThrottlePerSec = 0
	f.ExplainThresholdRows = 0
	f.PreconnectDelaySec = 0
	f.McpEnabled = false
	f.McpHeld = false
	f.McpDescription = ""
	f.McpReadMode = ""
	f.McpMaskedMode = ""
	f.McpWriteMode = ""
	f.McpDdlMode = ""
	f.McpAutoExplain = false
	f.McpReview = model.McpReview{}
	f.McpStatementTimeoutSec = 0
	f.McpTables = nil
	f.MaskReviewOn = false
}

// Test never errors; it uses the saved file's secret server-side, so it is not auth-gated.
func (s *Service) Test(id string) TestResult {
	r, err := resolve(s.deps.Conns, s.deps.Files, id)
	if err != nil {
		msg := errorMessage(err)
		return TestResult{OK: false, Error: &msg}
	}
	// A fresh id per call: Preconnect.Start kills what is tracked under an id, so a shared id would
	// kill the live tunnel.
	r.config.ID = "test:" + ids.NewID()

	ctx, cancel := context.WithCancel(context.Background())
	run := &attempt{done: make(chan struct{}), cancel: cancel}
	s.mu.Lock()
	if s.closed {
		s.mu.Unlock()
		cancel()
		msg := errorMessage(ipcerr.T(ipcerr.CodeUnavailable, "backend.studio.connection.shuttingDown.body", nil))
		return TestResult{OK: false, Error: &msg}
	}
	s.tests[run] = struct{}{}
	s.mu.Unlock()
	defer func() {
		s.deps.Preconnect.Stop(r.config.ID)
		cancel()
		s.mu.Lock()
		delete(s.tests, run)
		s.mu.Unlock()
		close(run.done)
	}()

	if r.preconnect != nil {
		err := s.deps.Backend.RunPreconnect(ctx, nil, *r.preconnect, r.preconnectDelay, func(opCtx context.Context) error {
			_, err := s.deps.Preconnect.Start(opCtx, r.config.ID, *r.preconnect, readyCheck(r.readyAddr), r.preconnectDelay)
			return err
		})
		if err != nil {
			msg := errorMessage(err)
			return TestResult{OK: false, Error: &msg}
		}
	}
	serverVersion, err := s.deps.Backend.Test(ctx, r.config)
	if err != nil {
		msg := errorMessage(err)
		return TestResult{OK: false, Error: &msg}
	}
	return TestResult{OK: true, ServerVersion: &serverVersion}
}

// Connect shares one attempt per id: concurrent callers get its result; Disconnect/Remove cancel it
// via abortInFlight.
func (s *Service) Connect(id string) (model.ConnectionState, error) {
	return s.ConnectContext(context.Background(), id)
}

// ConnectContext is Connect carrying the caller's context values, not its cancellation, which
// belongs to abortInFlight.
func (s *Service) ConnectContext(parent context.Context, id string) (model.ConnectionState, error) {
	for {
		s.mu.Lock()
		if s.closed {
			s.mu.Unlock()
			return model.ConnectionState{}, ipcerr.T(ipcerr.CodeUnavailable, "backend.studio.connection.shuttingDown.body", nil)
		}
		// A Connect mid-teardown waits then starts fresh, avoiding a race with the teardown's
		// disconnect.
		if t, ok := s.tearing[id]; ok {
			s.mu.Unlock()
			<-t.done
			continue
		}
		prev, ok := s.inFlight[id]
		if !ok {
			break
		}
		s.mu.Unlock()
		<-prev.done
		// Waiters on an aborted attempt get its result, not a fresh one: teardown may delete the
		// row.
		return prev.state, prev.err
	}
	ctx, cancel := context.WithCancel(context.WithoutCancel(parent))
	a := &attempt{done: make(chan struct{}), cancel: cancel}
	s.inFlight[id] = a
	s.mu.Unlock()

	a.state, a.err = s.doConnect(id, ctx)
	cancel() // releases ctx's resources; a no-op if already cancelled

	// Dropped before done closes so a woken waiter never finds it registered.
	s.mu.Lock()
	if s.inFlight[id] == a {
		delete(s.inFlight, id)
	}
	s.mu.Unlock()
	close(a.done)

	return a.state, a.err
}

// beginTeardown marks id as torn down until the returned func runs; Connect holds off meanwhile.
func (s *Service) beginTeardown(id string) (end func()) {
	s.mu.Lock()
	defer s.mu.Unlock()
	_, end = s.beginTeardownLocked(id)
	return end
}

// beginTeardownLocked is beginTeardown with s.mu held by the caller.
func (s *Service) beginTeardownLocked(id string) (*teardown, func()) {
	t, ok := s.tearing[id]
	if !ok {
		t = &teardown{done: make(chan struct{})}
		s.tearing[id] = t
	} else {
		t.joined = true
	}
	t.n++
	return t, func() {
		s.mu.Lock()
		defer s.mu.Unlock()
		if t.n--; t.n == 0 {
			delete(s.tearing, id)
			close(t.done)
		}
	}
}

// abortInFlight cancels and awaits id's in-flight Connect so its last emit lands before the
// teardown's.
func (s *Service) abortInFlight(id string) {
	s.mu.Lock()
	a, ok := s.inFlight[id]
	s.mu.Unlock()
	if ok {
		a.cancel()
		<-a.done
	}
}

func (s *Service) connecting(id string) bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	_, ok := s.inFlight[id]
	return ok
}

// doConnect returns a Go error only for pre-checks; attemptConnect failures become the error state.
func (s *Service) doConnect(id string, ctx context.Context) (model.ConnectionState, error) {
	summary, err := s.deps.Conns.Get(id)
	if err != nil {
		return model.ConnectionState{}, ipcerr.Wrap(err)
	}
	if summary == nil {
		return model.ConnectionState{}, errConnectionNotFound()
	}

	s.emitState(model.ConnectionState{ConnectionID: id, Status: "connecting", Since: nowMillis()})

	state, connErr := s.attemptConnect(id, ctx)
	if connErr == nil {
		return state, nil
	}

	msg := errorMessage(connErr)
	errState := model.ConnectionState{ConnectionID: id, Status: "error", Error: &msg, Since: nowMillis()}
	s.emitState(errState)
	return errState, nil
}

// attemptConnect resolves, runs pre-connect, connects, arms the sidecar, then invalidates metadata;
// ctx is rechecked between steps so a racing abort is never undone.
func (s *Service) attemptConnect(id string, ctx context.Context) (model.ConnectionState, error) {
	r, err := resolve(s.deps.Conns, s.deps.Files, id)
	if err != nil {
		return model.ConnectionState{}, err
	}

	started := false
	if r.preconnect != nil {
		err := s.deps.Backend.RunPreconnect(ctx, &id, *r.preconnect, r.preconnectDelay, func(opCtx context.Context) error {
			_, err := s.deps.Preconnect.Start(opCtx, id, *r.preconnect, readyCheck(r.readyAddr), r.preconnectDelay)
			return err
		})
		if err != nil {
			// A cancelled script with ctx alive is the user's Cancel, not a failure: end
			// disconnected.
			if ctx.Err() != nil || errors.Is(err, context.Canceled) {
				return s.finalizeAbortedAttempt(id)
			}
			return model.ConnectionState{}, err
		}
		started = true
	}

	// Installed just before Connect, from the summary already read above.
	s.deps.Backend.SetThrottle(id, r.throttlePerSec)
	result, err := s.deps.Backend.Connect(ctx, r.config)
	if err != nil {
		if started {
			s.deps.Preconnect.Stop(id)
		}
		if ctx.Err() != nil {
			return s.finalizeAbortedAttempt(id)
		}
		return model.ConnectionState{}, err
	}

	if r.preconnectSidecar {
		// Overrides the settle-window auto-detection: always arm here.
		s.deps.Preconnect.Arm(id)
	}
	if afterArm := s.StateOf(id); afterArm.Status == "error" {
		return afterArm, nil
	}
	if ctx.Err() != nil {
		return s.finalizeAbortedAttempt(id)
	}

	state := model.ConnectionState{
		ConnectionID: id, Status: "connected", ServerVersion: &result.ServerVersion,
		Since: nowMillis(), Caps: result.Caps,
	}
	s.emitState(state)
	// Renderer in-memory copies drop on this push; persisted L1 rows survive, so reopened paths
	// refetch.
	s.metadataInvalidated.Emit(id)
	return state, nil
}

// finalizeAbortedAttempt undoes a cancelled attempt's adapter and sidecar; both calls are
// idempotent.
func (s *Service) finalizeAbortedAttempt(id string) (model.ConnectionState, error) {
	_ = s.deps.Backend.Disconnect(context.Background(), id)
	s.deps.Preconnect.Stop(id)
	state := model.ConnectionState{ConnectionID: id, Status: "disconnected", Since: nowMillis()}
	if existing, err := s.deps.Conns.Get(id); err == nil && existing != nil {
		// Disconnect raced us, not Remove: the row is still there, so keep states[id] in sync.
		s.emitState(state)
	} else {
		// Remove raced us: the row, and likely its states entry, is already gone.
		s.mu.Lock()
		delete(s.states, id)
		s.mu.Unlock()
	}
	return state, nil
}

func (s *Service) Disconnect(id string) (model.ConnectionState, error) {
	// Abort a racing Connect, else it re-registers a live adapter after "disconnected".
	defer s.beginTeardown(id)()
	s.abortInFlight(id)
	s.deps.Preconnect.Stop(id)
	_ = s.deps.Backend.Disconnect(context.Background(), id)
	// Cached metadata stays: it is on disk.
	state := model.ConnectionState{ConnectionID: id, Status: "disconnected", Since: nowMillis()}
	s.emitState(state)
	return state, nil
}

// MarkLost sets error on a connection whose adapter stopped answering; no-op unless connected and
// idle.
func (s *Service) MarkLost(id, detail string) {
	s.mu.Lock()
	_, tearing := s.tearing[id]
	if s.states[id].Status != "connected" || s.inFlight[id] != nil || tearing {
		s.mu.Unlock()
		return
	}
	t, end := s.beginTeardownLocked(id)
	s.mu.Unlock()
	defer end()
	s.deps.Preconnect.Stop(id)
	_ = s.deps.Backend.Disconnect(context.Background(), id)
	msg := i18n.T("backend.studio.connection.lost.error", map[string]string{"detail": detail})
	state := model.ConnectionState{ConnectionID: id, Status: "error", Error: &msg, Since: nowMillis()}
	// Under emitMu a joiner's emit either ran already (joined set) or runs after ours.
	s.emitMu.Lock()
	defer s.emitMu.Unlock()
	s.mu.Lock()
	joined := t.joined
	if !joined {
		s.states[id] = state
	}
	s.mu.Unlock()
	if !joined {
		s.stateChanged.Emit(state)
	}
}

// States returns every known state sorted by connection id; map iteration order is random.
func (s *Service) States() []model.ConnectionState {
	s.mu.Lock()
	out := make([]model.ConnectionState, 0, len(s.states))
	for _, st := range s.states {
		out = append(out, st)
	}
	s.mu.Unlock()
	sort.Slice(out, func(i, j int) bool { return out[i].ConnectionID < out[j].ConnectionID })
	return out
}

func (s *Service) StateOf(id string) model.ConnectionState {
	s.mu.Lock()
	defer s.mu.Unlock()
	if st, ok := s.states[id]; ok {
		return st
	}
	return model.ConnectionState{ConnectionID: id, Status: "disconnected", Since: nowMillis()}
}

func (s *Service) SecretsStatus() secrets.Status { return s.deps.Files.Secrets().Status() }

func (s *Service) OnStateChange(fn func(model.ConnectionState)) (unsubscribe func()) {
	return s.stateChanged.Subscribe(fn)
}

func (s *Service) OnMetadataInvalidated(fn func(connectionID string)) (unsubscribe func()) {
	return s.metadataInvalidated.Subscribe(fn)
}

func (s *Service) OnListChanged(fn func([]model.ConnectionSummary)) (unsubscribe func()) {
	return s.listChanged.Subscribe(fn)
}
