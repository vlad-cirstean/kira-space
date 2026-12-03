// Package logsession is the paged, resumable `git log` walk; a full page stops reading stdout, so
// git blocks and holds the position.
package logsession

import (
	"context"
	"errors"
	"fmt"
	"io"
	"maps"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

const DefaultPageSize = 5000

// defaultIdleReclaim reclaims a paused `git log` after 5 minutes idle, matching
// gitsession.defaultLingerFor.
const defaultIdleReclaim = 5 * time.Minute

const readChunkSize = 64 * 1024

// Deps is what a Session needs to spawn and run bounded reads; Read is (*gitclient.Repo).Read,
// injected so this package needs no registry.
type Deps struct {
	Runner  gitclient.Runner
	GitPath string
	Dir     string
	Read    func(ctx context.Context, fn func(ctx context.Context) error) error
}

// Options configures one Session.
type Options struct {
	Walk porcelain.WalkSpec
	// PageSize <= 0 means DefaultPageSize.
	PageSize int
	// IdleReclaim == 0 means defaultIdleReclaim; < 0 never reclaims.
	IdleReclaim time.Duration
	// PrecomputedTotal, when set, short-circuits Remaining's rev-list --count.
	PrecomputedTotal *int
}

// Outcome is one ReadPage call's result.
type Outcome struct {
	Appended  int
	Exhausted bool
	// Stale is true when a reclaimed session's resume found refs moved: --skip assumes the same rev
	// set, so the caller must reset and retry.
	Stale bool
}

type Session struct {
	deps Deps
	opts Options

	spawnCtx    context.Context
	cancelSpawn context.CancelFunc

	mu          sync.Mutex
	proc        gitclient.Process
	splitter    *porcelain.RecordSplitter // NUL-delimited FIELD stream, not whole records
	grouper     *porcelain.FieldGrouper   // groups splitter's fields into FieldCount-sized records
	currentArgs []string
	pending     []porcelain.CommitRecord
	loadedCount int
	// readCount is records consumed from the stream (delivered or pending): the --skip offset on a
	// reclaimed resume.
	readCount int
	// eof is whether the walk's process has drained, not whether the caller has seen everything.
	eof          bool
	baseSnapshot map[string]string // refname to object id before the first spawn
	reclaimTimer *time.Timer
	cachedTotal  *int
	// failed is set once on a split or parse error: the process is killed and every ReadPage
	// returns it, not resuming with --skip.
	failed error
}

// exhaustedLocked is what callers mean by "exhausted": the process drained and every produced
// record was delivered; it makes ReadPage's one-record lookahead safe.
func (s *Session) exhaustedLocked() bool { return s.eof && len(s.pending) == 0 }

// Open constructs a Session; nothing spawns until the first ReadPage.
func Open(deps Deps, opts Options) *Session {
	if opts.PageSize <= 0 {
		opts.PageSize = DefaultPageSize
	}
	if opts.IdleReclaim == 0 {
		opts.IdleReclaim = defaultIdleReclaim
	}
	spawnCtx, cancel := context.WithCancel(context.Background())
	return &Session{deps: deps, opts: opts, spawnCtx: spawnCtx, cancelSpawn: cancel}
}

// ReadPage reads up to one page of records, calling sink in walk order; a page filling mid-read
// carries parsed records to the next call.
func (s *Session) ReadPage(ctx context.Context, sink func(porcelain.CommitRecord)) (Outcome, error) {
	s.mu.Lock()
	defer s.mu.Unlock()

	s.disarmReclaimLocked()

	if s.failed != nil {
		return Outcome{}, s.failed
	}

	if s.exhaustedLocked() {
		return Outcome{Exhausted: true}, nil
	}

	// Guards against re-spawning after EOF while a lookahead record is parked in pending, which
	// would re-walk history.
	if s.proc == nil && !s.eof {
		stale, err := s.spawnOrResumeLocked(ctx)
		if err != nil {
			return Outcome{}, err
		}
		if stale {
			return Outcome{Stale: true}, nil
		}
	}

	pageSize := s.opts.PageSize
	appended := s.drainPendingLocked(sink, pageSize)

	appended, err := s.fillLocked(ctx, sink, pageSize, appended)
	if err != nil {
		return Outcome{}, err
	}

	if !s.eof {
		s.armReclaimLocked()
	}

	return Outcome{Appended: appended, Exhausted: s.exhaustedLocked()}, nil
}

// drainPendingLocked delivers up to pageSize records queued by a prior lookahead and returns the
// count. Caller holds mu.
func (s *Session) drainPendingLocked(sink func(porcelain.CommitRecord), pageSize int) int {
	appended := 0
	for len(s.pending) > 0 && appended < pageSize {
		sink(s.pending[0])
		s.pending = s.pending[1:]
		appended++
		s.loadedCount++
	}
	return appended
}

// fillLocked is ReadPage's read-until-page-full-or-EOF loop, continuing after drainPendingLocked's
// records.
func (s *Session) fillLocked(ctx context.Context, sink func(porcelain.CommitRecord), pageSize, appended int) (int, error) {
	for !s.eof && (appended < pageSize || len(s.pending) == 0) {
		chunk, readErr := s.readChunkLocked(ctx)
		if len(chunk) > 0 {
			var err error
			appended, err = s.consumeChunkLocked(chunk, sink, pageSize, appended)
			if err != nil {
				return appended, err
			}
		}
		if readErr != nil {
			if errors.Is(readErr, io.EOF) {
				if err := s.finishEOFLocked(ctx); err != nil {
					return appended, err
				}
				break
			}
			return appended, readErr
		}
	}
	return appended, nil
}

// consumeChunkLocked splits one raw chunk into NUL-delimited fields, groups FieldCount of them into
// a record, and delivers or queues it.
func (s *Session) consumeChunkLocked(chunk []byte, sink func(porcelain.CommitRecord), pageSize, appended int) (int, error) {
	toks, splitErr := s.splitter.Push(chunk)
	if splitErr != nil {
		return appended, s.failLocked(splitErr)
	}
	for _, fields := range s.grouper.Push(toks) {
		cr, parseErr := porcelain.ParseLogRecord(fields)
		if parseErr != nil {
			return appended, s.failLocked(parseErr)
		}
		s.readCount++
		if appended < pageSize {
			sink(cr)
			appended++
			s.loadedCount++
		} else {
			s.pending = append(s.pending, cr)
		}
	}
	return appended, nil
}

// failLocked marks the session permanently failed: after a split or parse error the splitter
// position and readCount diverge from what the child wrote.
func (s *Session) failLocked(err error) error {
	if s.proc != nil {
		_ = s.proc.Close()
		s.proc = nil
	}
	s.eof = false // a hard failure: exhaustedLocked must stay false
	s.failed = fmt.Errorf("logsession: %w", err)
	return s.failed
}

// finishEOFLocked is fillLocked's EOF tail: flush the splitter and grouper (leftovers are a
// protocol violation), reap the child, classify its exit.
func (s *Session) finishEOFLocked(ctx context.Context) error {
	var protoErr error
	if flushed := s.splitter.Flush(); len(flushed) > 0 {
		protoErr = fmt.Errorf("unterminated trailing field at EOF (%d bytes)", len(flushed))
	} else if pending := s.grouper.Flush(); len(pending) > 0 {
		protoErr = fmt.Errorf("unterminated trailing record at EOF (%d fields short of a full record)", len(pending))
	}
	res, waitErr := s.proc.Wait()
	s.proc = nil
	if waitErr != nil {
		return waitErr
	}
	// git's own failure (its stderr) outranks the partial record it left.
	if cerr := gitclient.Classify(ctx, s.currentArgs, res, nil); cerr != nil {
		return cerr
	}
	if protoErr != nil {
		return s.failLocked(protoErr)
	}
	s.eof = true
	return nil
}

// spawnOrResumeLocked starts the walk or resumes a reclaimed one via --skip, after comparing the
// ref snapshot with the one captured before the first spawn.
func (s *Session) spawnOrResumeLocked(ctx context.Context) (stale bool, err error) {
	snap, err := s.snapshot(ctx)
	if err != nil {
		return false, err
	}

	var args []string
	if s.readCount == 0 {
		s.baseSnapshot = snap
		args = porcelain.LogSessionArgs(s.opts.Walk)
	} else {
		if !maps.Equal(s.baseSnapshot, snap) {
			return true, nil
		}
		args = porcelain.LogSessionSkipArgs(s.opts.Walk, s.readCount)
	}

	proc, err := s.deps.Runner.Start(s.spawnCtx, s.deps.GitPath, gitclient.Spec{Dir: s.deps.Dir, Args: args, ReadOnly: true})
	if err != nil {
		return false, err
	}
	s.proc = proc
	s.currentArgs = args
	s.splitter = porcelain.NewRecordSplitter(0)
	s.grouper = porcelain.NewFieldGrouper(porcelain.FieldCount)
	return false, nil
}

// readChunkLocked reads one raw chunk off stdout; a cancelled ctx kills the child and returns
// promptly.
func (s *Session) readChunkLocked(ctx context.Context) ([]byte, error) {
	type result struct {
		b   []byte
		err error
	}
	stdout := s.proc.Stdout()
	ch := make(chan result, 1)
	go func() {
		buf := make([]byte, readChunkSize)
		n, err := stdout.Read(buf)
		ch <- result{b: buf[:n], err: err}
	}()
	select {
	case r := <-ch:
		return r.b, r.err
	case <-ctx.Done():
		_ = s.proc.Close()
		s.proc = nil
		return nil, ctx.Err()
	}
}

func (s *Session) snapshot(ctx context.Context) (map[string]string, error) {
	args := porcelain.RefSnapshotArgs()
	var stdout []byte
	err := s.deps.Read(ctx, func(ctx context.Context) error {
		res, runErr := gitclient.Run(ctx, s.deps.Runner, s.deps.GitPath, gitclient.Spec{Dir: s.deps.Dir, Args: args, ReadOnly: true})
		if cerr := gitclient.Classify(ctx, args, res, runErr); cerr != nil {
			return cerr
		}
		stdout = res.Stdout
		return nil
	})
	if err != nil {
		return nil, err
	}
	return porcelain.ParseRefSnapshot(stdout)
}

// Remaining is one `rev-list --count` over the rev set, cached for the Session's life; a caller
// discards a Session outliving a ref change.
func (s *Session) Remaining(ctx context.Context) (int, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.opts.PrecomputedTotal != nil {
		remaining := *s.opts.PrecomputedTotal - s.loadedCount
		if remaining < 0 {
			remaining = 0
		}
		return remaining, nil
	}
	if s.cachedTotal == nil {
		total, err := s.countTotal(ctx)
		if err != nil {
			return 0, err
		}
		s.cachedTotal = &total
	}
	remaining := *s.cachedTotal - s.loadedCount
	if remaining < 0 {
		remaining = 0
	}
	return remaining, nil
}

func (s *Session) countTotal(ctx context.Context) (int, error) {
	args := append([]string{"rev-list", "--count"}, porcelain.WalkArgs(s.opts.Walk)...)
	var total int
	err := s.deps.Read(ctx, func(ctx context.Context) error {
		res, runErr := gitclient.Run(ctx, s.deps.Runner, s.deps.GitPath, gitclient.Spec{Dir: s.deps.Dir, Args: args, ReadOnly: true})
		if cerr := gitclient.Classify(ctx, args, res, runErr); cerr != nil {
			return cerr
		}
		n, perr := strconv.Atoi(strings.TrimSpace(string(res.Stdout)))
		if perr != nil {
			return fmt.Errorf("logsession: rev-list --count: unparseable output %q: %w", res.Stdout, perr)
		}
		total = n
		return nil
	})
	return total, err
}

func (s *Session) LoadedCount() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.loadedCount
}

func (s *Session) Exhausted() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.exhaustedLocked()
}

// Failed reports a permanently failed Session, which gitsession/walk.go readPageLocked uses to tell
// from a resumable error; only Failed discards loaded rows.
func (s *Session) Failed() bool {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.failed != nil
}

// armReclaimLocked arms the idle-reclaim timer unless IdleReclaim < 0. Caller holds mu.
func (s *Session) armReclaimLocked() {
	if s.opts.IdleReclaim < 0 {
		return
	}
	s.reclaimTimer = time.AfterFunc(s.opts.IdleReclaim, func() {
		s.mu.Lock()
		defer s.mu.Unlock()
		if s.proc != nil {
			_ = s.proc.Close()
			s.proc = nil
		}
	})
}

func (s *Session) disarmReclaimLocked() {
	if s.reclaimTimer != nil {
		s.reclaimTimer.Stop()
		s.reclaimTimer = nil
	}
}

// Close stops the session's process and reclaim timer; idempotent.
func (s *Session) Close() {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.disarmReclaimLocked()
	s.cancelSpawn()
	if s.proc != nil {
		_ = s.proc.Close()
		s.proc = nil
	}
}
