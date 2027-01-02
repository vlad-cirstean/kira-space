package main

import (
	"context"
	"database/sql"
	"encoding/base64"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"runtime"
	"runtime/debug"
	"sync"
	"time"

	"github.com/cenkalti/backoff/v5"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/datastore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/internal/filelock"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/logging"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

const (
	lockFile = "data.lock"
	logName  = "data"
	// stopBound cuts a block that does not close; the drains inside it run one after another.
	stopBound = 8 * time.Second
	// The program before this one can still be closing when its successor starts.
	lockWait = stopBound + 2*time.Second
	lockPoll = 50 * time.Millisecond
)

// blockOptions is what the block is assembled from.
type blockOptions struct {
	Home   string
	DB     *sql.DB
	Cipher *secrets.Cipher
	// Core asks the core, and carries the push events.
	Core  doorwire.Core
	Texts door.Texts
}

// block is the assembled Go block.
type block struct {
	Doors doorwire.Block
	// Services are the app's methods the block answers, passed through by the core.
	Services []any
	Streams  map[string]func(sidecar.Stream)
	// Close stops the block: sessions, server, kept values, connections, folders.
	Close func()
}

// newBlockFunc assembles the block. It may call the core, which answers while Start is pending.
type newBlockFunc func(context.Context, blockOptions) (*block, error)

type state int

const (
	idle state = iota
	starting
	started
	failed
)

type program struct {
	server   *sidecar.Server
	newBlock newBlockFunc
	readKey  keyReader

	// settled closes once Start's answer, good or not, is queued.
	settled    chan struct{}
	settleOnce sync.Once
	stopOnce   sync.Once
	stopBound  time.Duration

	mu      sync.Mutex
	state   state
	failure error
	block   *block
	db      *sql.DB
	lock    *os.File
}

func newProgram(server *sidecar.Server, newBlock newBlockFunc, readKey keyReader) *program {
	return &program{server: server, newBlock: newBlock, readKey: readKey, settled: make(chan struct{}), stopBound: stopBound}
}

// unstarted reports that no Start arrived yet.
func (p *program) unstarted() bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.state == idle
}

// DoorLife is answered before Start finished, as DoorKey is; boundmethods reads its name.
type DoorLife struct{ p *program }

// Start opens the home and assembles the block.
func (l DoorLife) Start(ctx context.Context, args door.LifeStart) (door.LifeStarted, error) {
	return door.LifeStarted{Go: runtime.Version()}, l.p.start(ctx, args)
}

func (p *program) start(ctx context.Context, args door.LifeStart) error {
	p.mu.Lock()
	switch p.state {
	case failed:
		defer p.mu.Unlock()
		return p.failure
	case starting, started:
		p.mu.Unlock()
		return ipcerr.Contract("DoorLife.Start was already called")
	}
	p.state = starting
	p.mu.Unlock()

	err := p.boot(ctx, args)

	p.mu.Lock()
	defer p.mu.Unlock()
	if err != nil {
		slog.Error("start failed", "scope", "lifecycle", "err", err)
		p.release()
		p.state, p.failure = failed, ipcerr.Wrap(err)
		return p.failure
	}
	p.state = started
	return nil
}

func (p *program) answered() {
	p.mu.Lock()
	done := p.state == started || p.state == failed
	p.mu.Unlock()
	if done {
		p.settleOnce.Do(func() { close(p.settled) })
	}
}

// boot runs Start's steps. A panic's value is never printed: it could quote the key.
func (p *program) boot(ctx context.Context, args door.LifeStart) (err error) {
	defer func() {
		if v := recover(); v != nil {
			slog.Error("start panicked", "scope", "lifecycle", "type", fmt.Sprintf("%T", v), "stack", string(debug.Stack()))
			err = errors.New("DoorLife.Start: panic")
		}
	}()
	if !filepath.IsAbs(args.Home) {
		return ipcerr.Contract("DoorLife.Start: home is not an absolute path")
	}
	logs := config.LogsDirAt(args.Home)
	if err := logging.InitNamed(logs, logName, config.IsDev()); err != nil {
		return fmt.Errorf("open the log folder: %w", err)
	}
	logging.SweepNamed(logs, logName)
	if p.lock, err = takeLock(ctx, filepath.Join(args.Home, lockFile)); err != nil {
		return err
	}
	if p.db, err = datastore.Open(args.Home); err != nil {
		return err
	}
	cipher, err := newCipher(args)
	if err != nil {
		return err
	}
	built, err := p.newBlock(ctx, blockOptions{
		Home: args.Home, DB: p.db, Cipher: cipher, Core: doorwire.Out(p.server, p.deny), Texts: args.Texts,
	})
	if err != nil {
		return err
	}
	// deny reads it while the block is already running.
	p.mu.Lock()
	defer p.mu.Unlock()
	p.block = built
	return nil
}

func takeLock(ctx context.Context, path string) (*os.File, error) {
	return backoff.Retry(ctx, func() (*os.File, error) {
		f, ok, err := filelock.TryLock(path)
		if err != nil {
			return nil, backoff.Permanent(err)
		}
		if !ok {
			return nil, errors.New("another program holds this home's data")
		}
		return f, nil
	}, backoff.WithBackOff(backoff.NewConstantBackOff(lockPoll)), backoff.WithMaxElapsedTime(lockWait))
}

// newCipher builds the cipher from the key the core sent. Its bytes are cleared after; Go cannot
// promise the same for the string it came in.
func newCipher(args door.LifeStart) (*secrets.Cipher, error) {
	key, err := base64.StdEncoding.DecodeString(string(args.Key))
	defer clear(key)
	if err != nil {
		return nil, ipcerr.Contract("DoorLife.Start: the key is not base64")
	}
	s := args.Store
	cipher, err := secrets.FromKey(secrets.Status{
		Available: s.Available, Backend: s.Backend, InsecureFallback: s.InsecureFallback, Reason: s.Reason,
	}, key)
	if err != nil {
		return nil, ipcerr.Contract("DoorLife.Start: %s", err)
	}
	return cipher, nil
}

// deny refuses an approval the core cannot be shown.
func (p *program) deny(ref, reason string) {
	slog.Warn("approval denied", "scope", "doors", "ref", ref, "reason", reason)
	p.mu.Lock()
	b := p.block
	p.mu.Unlock()
	if b == nil {
		return
	}
	if _, err := b.Doors.Approvals.Answer(p.server.Context(), door.ApprovalAnswer{Ref: ref}); err != nil {
		slog.Warn("deny an approval", "scope", "doors", "ref", ref, "err", err)
	}
}

// life is the block's Life with Stop run by the program, once.
type life struct {
	in.Life
	p *program
}

func (l life) Stop(context.Context, door.Empty) (door.Empty, error) {
	l.p.stop()
	return door.Empty{}, nil
}

// handlers serve what the settled program answers, with the services to shut down at the end.
func (p *program) handlers() (sidecar.Handlers, []any) {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.state == failed {
		return sidecar.Handlers{Refuse: p.failure}, nil
	}
	doors := p.block.Doors
	doors.Life = life{doors.Life, p}
	return sidecar.Handlers{
		Bindings: sidecar.NewBindings(append(doorwire.In(doors), p.block.Services...)),
		Streams:  p.block.Streams,
	}, p.block.Services
}

// stop closes the block, then the file and the lock, once. A block still closing after stopBound
// loses the file and the lock, so the next program can start.
func (p *program) stop() {
	p.stopOnce.Do(func() {
		p.mu.Lock()
		b := p.block
		p.mu.Unlock()
		if b != nil && b.Close != nil {
			closed := make(chan struct{})
			go func() {
				defer close(closed)
				b.Close()
			}()
			select {
			case <-closed:
			case <-time.After(p.stopBound):
				slog.Warn("the block did not close in time", "scope", "lifecycle", "bound", p.stopBound)
			}
		}
		p.mu.Lock()
		defer p.mu.Unlock()
		p.release()
	})
}

// release drops the file and the lock; the caller holds mu.
func (p *program) release() {
	if p.db != nil {
		if err := p.db.Close(); err != nil {
			slog.Warn("close data.db", "scope", "lifecycle", "err", err)
		}
		p.db = nil
	}
	if p.lock != nil {
		_ = p.lock.Close()
		p.lock = nil
	}
}
