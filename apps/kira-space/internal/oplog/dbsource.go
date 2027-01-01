package oplog

import (
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/kiratime"
	"github.com/kirathecat/kira-studio/internal/redact"
)

// The two op events by name, as the database engine's users read them back from the log.
const (
	DbEventOpStart = "op:start"
	DbEventOpEnd   = "op:end"
)

const (
	// pruneEveryDbOps bounds database rows between prunes.
	pruneEveryDbOps = 500
	// DbHardCapRows caps the database rows kept.
	DbHardCapRows = 20_000

	maxDbCommandBytes = 64 * 1024
	maxDbErrorBytes   = 8 * 1024
)

// opEndStatuses is op:end's status enum, never "running".
var opEndStatuses = map[string]bool{"ok": true, "error": true, "cancelled": true}

const appExitedError = "app exited"

// DbSource turns the database op notices into Log records; incognito ops show live, never stored.
type DbSource struct {
	log           *Log
	prune         func(category string, cutoff time.Time, maxRows int) error
	retentionDays func() int

	mu       sync.Mutex
	ops      map[string]*inFlight
	finished int
	stopped  bool
}

// NewDbSource builds the source; prune is the store's PruneCategory.
func NewDbSource(log *Log, prune func(string, time.Time, int) error, retentionDays func() int) *DbSource {
	return &DbSource{log: log, prune: prune, retentionDays: retentionDays, ops: map[string]*inFlight{}}
}

// Start prunes once.
func (d *DbSource) Start() { d.pruneDb() }

// Stop finishes the ops that never ended; later notices are dropped.
func (d *DbSource) Stop() {
	d.mu.Lock()
	defer d.mu.Unlock()
	d.stopped = true
	d.settleAll()
}

func (d *DbSource) pruneDb() {
	if d.prune == nil {
		return
	}
	cutoff := time.Now().AddDate(0, 0, -d.retentionDays())
	if err := d.prune(CategoryDB, cutoff, DbHardCapRows); err != nil {
		slog.Warn("db op prune failed", "scope", "oplog", "err", err)
	}
}

// inFlight is what op:end needs from op:start; dup marks a reused id, so only live updates go out.
type inFlight struct {
	rec       Record
	incognito bool
	dup       bool
}

// Started records one op's start.
func (d *DbSource) Started(evt door.DbOpStarted) {
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.stopped || !model.ValidOpKind(evt.Kind) {
		return
	}
	if !model.ValidOpSource(evt.Source) {
		evt.Source = "user"
	}
	rec := Record{
		ID: evt.OpID, StartedAt: evt.StartedAt, Category: CategoryDB, Kind: evt.Kind, Status: StatusRunning,
		Module: ModuleDB, Trigger: evt.Source, Source: evt.Source, Repeat: 1, Steps: []Step{}, Cancellable: true,
		ConnectionID: evt.ConnectionID, TabID: evt.TabID,
	}
	rec.Subject = evt.ConnectionName
	if evt.DelayMs > 0 {
		rec.DelayMs = &evt.DelayMs
	}
	op := &inFlight{rec: rec, incognito: evt.Incognito}
	if !d.log.Admit(rec, !evt.Incognito) {
		op.dup = true
		d.log.Announce(rec)
	}
	d.ops[evt.OpID] = op
}

// Ended settles the op's record.
func (d *DbSource) Ended(evt door.DbOpEnded) {
	d.mu.Lock()
	defer d.mu.Unlock()
	if d.stopped || !opEndStatuses[evt.Status] || !d.end(evt) {
		return
	}
	if d.finished++; d.finished >= pruneEveryDbOps {
		d.finished = 0
		d.pruneDb()
	}
}

// end reports whether a stored row was settled.
func (d *DbSource) end(evt door.DbOpEnded) bool {
	op, ok := d.ops[evt.OpID]
	delete(d.ops, evt.OpID)
	if !ok {
		// An op:end with no op:start shows once as a "test" op so the panel never loses a result.
		op = &inFlight{rec: Record{
			ID: evt.OpID, StartedAt: kiratime.NowISO(), Category: CategoryDB, Kind: "test", Module: ModuleDB,
			Trigger: "user", Source: "user", Repeat: 1, Steps: []Step{}, Status: StatusRunning,
		}, dup: true}
	}
	apply := func(r *Record) {
		r.Status = evt.Status
		r.DurationMs = &evt.DurationMs
		r.Rows = evt.Rows
		r.Path = evt.Path
		r.Cancellable = false
		r.Command, r.CommandTruncated = capCommand(evt.Command)
		r.Error = capError(evt.Error)
	}
	if op.dup {
		rec := op.rec
		apply(&rec)
		d.log.Announce(rec)
		return false
	}
	_, settled := d.log.Settle(evt.OpID, apply)
	return settled && !op.incognito
}

// settleAll finishes ops that never ended.
func (d *DbSource) settleAll() {
	now := time.Now()
	msg := appExitedError
	for id, op := range d.ops {
		delete(d.ops, id)
		if op.dup {
			continue
		}
		ms := 0
		if started, err := kiratime.ParseISO(op.rec.StartedAt); err == nil {
			ms = max(int(now.Sub(started).Milliseconds()), 0)
		}
		d.log.Settle(id, func(r *Record) {
			r.Status = StatusError
			r.DurationMs = &ms
			r.Error = &msg
			r.Cancellable = false
		})
	}
}

func capCommand(s *string) (*string, bool) {
	if s == nil || len(*s) <= maxDbCommandBytes {
		return s, false
	}
	c := redact.Cut(*s, maxDbCommandBytes)
	return &c, true
}

func capError(s *string) *string {
	if s == nil || len(*s) <= maxDbErrorBytes {
		return s
	}
	c := redact.Cut(*s, maxDbErrorBytes)
	return &c
}
