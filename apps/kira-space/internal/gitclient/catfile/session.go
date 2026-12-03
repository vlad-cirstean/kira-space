// Package catfile runs two persistent `git cat-file` processes (--batch-check for metadata, --batch for
// content), one request at a time. RepoEntry creates a Session lazily.
package catfile

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"
	"strconv"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
)

// DefaultMaxBlobBytes bounds how large a blob Read will actually fetch — a size discovered via
// --batch-check that exceeds this is reported as ErrTooLarge without ever asking --batch for the
// content, so a caller can never be handed a multi-gigabyte allocation by surprise.
const DefaultMaxBlobBytes = 10 << 20

// ErrTooLarge is Read's outcome for an object whose size (known from --batch-check, checked
// before any content read) exceeds the session's gate.
var ErrTooLarge = errors.New("catfile: blob exceeds the configured size gate")

// maxConsecutiveFailures opens the lazy-restart circuit breaker: further requests fail with errCircuitOpen
// instead of respawning a broken git.
const maxConsecutiveFailures = 3

// ErrInvalidRev rejects a rev the line protocol cannot frame (a newline would read as two
// requests and desync the stream); such revs use the one-shot path.
var ErrInvalidRev = errors.New("catfile: rev contains a newline")

var errCircuitOpen = errors.New("catfile: process failed 3 consecutive times, refusing to restart")

// Deps is what a Session needs to spawn its two processes.
type Deps struct {
	Runner  gitclient.Runner
	GitPath string
	Dir     string
}

// persistentProcess is one long-lived `git cat-file` child, one request in flight under its mutex. Spawned
// on the Session's context, not a request's, because gitclient.Runner ties process lifetime to the Start
// context.
type persistentProcess struct {
	runner   gitclient.Runner
	gitPath  string
	dir      string
	args     []string
	spawnCtx context.Context

	mu       sync.Mutex
	proc     gitclient.Process
	stdin    io.WriteCloser
	reader   *bufio.Reader
	failures int
}

// ensureStarted lazily spawns the child. Caller holds mu.
func (p *persistentProcess) ensureStarted() error {
	if p.proc != nil {
		return nil
	}
	if p.failures >= maxConsecutiveFailures {
		return errCircuitOpen
	}
	proc, err := p.runner.Start(p.spawnCtx, p.gitPath, gitclient.Spec{
		Dir: p.dir, Args: p.args, ReadOnly: true, Stdin: true,
	})
	if err != nil {
		p.failures++
		return err
	}
	p.proc = proc
	p.stdin = proc.Stdin()
	p.reader = bufio.NewReader(proc.Stdout())
	return nil
}

// fail tears the current child down (a queued request behind this one, or the next call, gets a
// fresh spawn attempt rather than hanging against a process that has already gone bad) and counts
// toward the circuit breaker. Caller holds mu.
func (p *persistentProcess) fail() {
	if p.proc != nil {
		_ = p.proc.Close()
	}
	p.proc, p.stdin, p.reader = nil, nil, nil
	p.failures++
}

// watchCtx closes proc once ctx is done. Process.Close is safe concurrently with Read/Write. Synchronous,
// not async: a request ctx is cancelled when the handler returns, so an async watcher could close a healthy
// process.
func watchCtx(ctx context.Context, proc gitclient.Process) (stop func() (fired bool)) {
	closed := make(chan struct{})
	stopAfter := context.AfterFunc(ctx, func() {
		defer close(closed)
		_ = proc.Close()
	})
	return func() bool {
		if stopAfter() {
			return false
		}
		<-closed
		return true
	}
}

// drop discards the current child without counting a failure: a ctx cancel is not a process
// fault and must not trip the circuit breaker. Caller holds mu.
func (p *persistentProcess) drop() {
	p.proc, p.stdin, p.reader = nil, nil, nil
}

// failOrCancel handles an I/O error mid-request. A fired watcher means this side killed the child
// for a cancelled ctx, so the error is the cancel, not a process fault: drop without counting.
func (p *persistentProcess) failOrCancel(ctx context.Context, stop func() bool, err error) error {
	if stop() {
		p.drop()
		return ctx.Err()
	}
	p.fail()
	return err
}

// request runs under mu, so concurrent callers queue FIFO. readResp returns an error only for protocol/IO
// failure; an "object missing" answer is not one and never trips the circuit breaker.
func (p *persistentProcess) request(ctx context.Context, line string, readResp func(*bufio.Reader) error) error {
	p.mu.Lock()
	defer p.mu.Unlock()
	if err := ctx.Err(); err != nil {
		return err
	}
	if err := p.ensureStarted(); err != nil {
		return err
	}
	stop := watchCtx(ctx, p.proc)
	if _, err := io.WriteString(p.stdin, line); err != nil {
		return p.failOrCancel(ctx, stop, err)
	}
	if err := readResp(p.reader); err != nil {
		return p.failOrCancel(ctx, stop, err)
	}
	if stop() {
		p.drop()
		return nil
	}
	p.failures = 0
	return nil
}

// requestPipelined is CheckMany's variant: request's write-then-read deadlocks once a batch (about a
// thousand revs) fills both pipes. Writing on its own goroutine while readResp drains removes that.
func (p *persistentProcess) requestPipelined(ctx context.Context, lines string, readResp func(*bufio.Reader) error) error {
	p.mu.Lock()
	defer p.mu.Unlock()
	if err := ctx.Err(); err != nil {
		return err
	}
	if err := p.ensureStarted(); err != nil {
		return err
	}
	stop := watchCtx(ctx, p.proc)
	// stdin is captured into a local before the goroutine starts, not read as p.stdin from
	// inside it: fail() (below, and the new early call on a respErr) nils p.stdin under mu as soon
	// as readResp returns, which could otherwise race this goroutine's own unsynchronized read of
	// that same field against a p that has already moved on.
	stdin := p.stdin
	writeErrCh := make(chan error, 1)
	go func() {
		_, werr := io.WriteString(stdin, lines)
		writeErrCh <- werr
	}()
	respErr := readResp(p.reader)
	if respErr != nil {
		// fail() (close stdin, kill) before draining writeErrCh: a writer blocked on a full stdin pipe
		// would otherwise deadlock this call and wedge p.mu.
		err := p.failOrCancel(ctx, stop, respErr)
		<-writeErrCh // drain: the writer goroutine must not leak past this call's own return.
		return err
	}
	writeErr := <-writeErrCh
	if writeErr != nil {
		return p.failOrCancel(ctx, stop, writeErr)
	}
	if stop() {
		p.drop()
		return nil
	}
	p.failures = 0
	return nil
}

func (p *persistentProcess) close() {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.proc != nil {
		_ = p.proc.Close()
	}
	p.proc, p.stdin, p.reader = nil, nil, nil
}

// Session is the `--batch-check`/`--batch` pair, lazily started, driven by revision strings.
type Session struct {
	maxBlobBytes int64
	check        *persistentProcess
	batch        *persistentProcess
	cancelSpawn  context.CancelFunc

	runner  gitclient.Runner
	gitPath string
	dir     string
}

// NewSession constructs a Session over deps — nothing is spawned until the first Check/Read.
// maxBlobBytes <= 0 defaults to DefaultMaxBlobBytes.
func NewSession(deps Deps, maxBlobBytes int64) *Session {
	if maxBlobBytes <= 0 {
		maxBlobBytes = DefaultMaxBlobBytes
	}
	spawnCtx, cancel := context.WithCancel(context.Background())
	return &Session{
		maxBlobBytes: maxBlobBytes,
		check: &persistentProcess{
			runner: deps.Runner, gitPath: deps.GitPath, dir: deps.Dir,
			args: []string{"cat-file", "--batch-check"}, spawnCtx: spawnCtx,
		},
		batch: &persistentProcess{
			runner: deps.Runner, gitPath: deps.GitPath, dir: deps.Dir,
			args: []string{"cat-file", "--batch"}, spawnCtx: spawnCtx,
		},
		cancelSpawn: cancel,
		runner:      deps.Runner, gitPath: deps.GitPath, dir: deps.Dir,
	}
}

// Check resolves rev via --batch-check alone — no content is ever read. Returns ErrMissing when
// git could not resolve rev. ctx can cancel a stalled reply — a hung child, or a partial
// clone's lazy blob fetch from its promisor remote — without blocking this caller, and every other
// caller queued behind it on the persistent process's own mutex, forever.
func (s *Session) Check(ctx context.Context, rev string) (ObjectInfo, error) {
	if strings.Contains(rev, "\n") {
		return ObjectInfo{}, ErrInvalidRev
	}
	var info ObjectInfo
	var found bool
	err := s.check.request(ctx, rev+"\n", func(r *bufio.Reader) error {
		var rerr error
		info, found, rerr = readHeader(r)
		return rerr
	})
	if err != nil {
		return ObjectInfo{}, err
	}
	if !found {
		return ObjectInfo{}, ErrMissing
	}
	return info, nil
}

// CheckMany resolves revs in one --batch-check round trip. Result is in order; an unresolvable rev gets a
// zero ObjectInfo, since one error return cannot report partial failure.
func (s *Session) CheckMany(ctx context.Context, revs []string) ([]ObjectInfo, error) {
	if len(revs) == 0 {
		return nil, nil
	}
	var sb strings.Builder
	for _, rev := range revs {
		if strings.Contains(rev, "\n") {
			return nil, ErrInvalidRev
		}
		sb.WriteString(rev)
		sb.WriteByte('\n')
	}
	infos := make([]ObjectInfo, len(revs))
	err := s.check.requestPipelined(ctx, sb.String(), func(r *bufio.Reader) error {
		for i := range revs {
			info, found, rerr := readHeader(r)
			if rerr != nil {
				return rerr
			}
			if found {
				infos[i] = info
			}
		}
		return nil
	})
	if err != nil {
		return nil, err
	}
	return infos, nil
}

// Read resolves rev and returns its content. Checks the size via --batch-check first (Check) and
// answers ErrTooLarge without ever asking --batch for the bytes when it exceeds the session's gate.
func (s *Session) Read(ctx context.Context, rev string) (ObjectInfo, []byte, error) {
	info, err := s.Check(ctx, rev)
	if err != nil {
		return ObjectInfo{}, nil, err
	}
	if info.Size > s.maxBlobBytes {
		return info, nil, ErrTooLarge
	}

	var content []byte
	var found, tooLarge bool
	var batchInfo ObjectInfo
	err = s.batch.request(ctx, rev+"\n", func(r *bufio.Reader) error {
		var rerr error
		batchInfo, found, rerr = readHeader(r)
		if rerr != nil || !found {
			return rerr
		}
		if batchInfo.Size > s.maxBlobBytes {
			// Still consumed exactly per readContent's own framing (Size bytes plus the trailing
			// LF) so the process's own stdout stream stays in sync for the next request.
			tooLarge = true
			_, rerr = io.CopyN(io.Discard, r, batchInfo.Size+1)
			return rerr
		}
		content, rerr = readContent(r, batchInfo.Size)
		return rerr
	})
	if err != nil {
		return ObjectInfo{}, nil, err
	}
	if !found {
		return ObjectInfo{}, nil, ErrMissing
	}
	if tooLarge {
		return batchInfo, nil, ErrTooLarge
	}
	return batchInfo, content, nil
}

// CheckOneShot is Check for a rev the batch protocol cannot frame (a newline). Runs `git rev-parse --verify
// <rev>` argv-only; non-zero exit means ErrMissing, as in ReadOneShot.
func (s *Session) CheckOneShot(ctx context.Context, rev string) (ObjectInfo, error) {
	res, err := gitclient.Run(ctx, s.runner, s.gitPath, gitclient.Spec{
		Dir: s.dir, Args: []string{"rev-parse", "--verify", rev}, ReadOnly: true,
	})
	if err != nil {
		return ObjectInfo{}, err
	}
	if res.ExitCode != 0 {
		return ObjectInfo{}, ErrMissing
	}
	return ObjectInfo{OID: strings.TrimSpace(string(res.Stdout))}, nil
}

// ReadOneShot answers a rev the batch protocol cannot frame (a newline in the path). Gates on `cat-file -s
// <rev>` first, argv-only, so size is checked before any unbounded read.
func (s *Session) ReadOneShot(ctx context.Context, rev string) (ObjectInfo, []byte, error) {
	// Pin the OID once: a mutable rev (HEAD:<path>) could resolve differently in each spawn.
	pinned, err := s.CheckOneShot(ctx, rev)
	if err != nil {
		return ObjectInfo{}, nil, err
	}
	rev = pinned.OID
	sizeRes, err := gitclient.Run(ctx, s.runner, s.gitPath, gitclient.Spec{
		Dir: s.dir, Args: []string{"cat-file", "-s", rev}, ReadOnly: true,
	})
	if err != nil {
		return ObjectInfo{}, nil, err
	}
	if sizeRes.ExitCode != 0 {
		return ObjectInfo{}, nil, ErrMissing
	}
	size, perr := strconv.ParseInt(strings.TrimSpace(string(sizeRes.Stdout)), 10, 64)
	if perr != nil {
		return ObjectInfo{}, nil, fmt.Errorf("catfile: cat-file -s %s: unparseable size %q: %w", rev, sizeRes.Stdout, perr)
	}
	if size > s.maxBlobBytes {
		return ObjectInfo{Type: "blob", Size: size}, nil, ErrTooLarge
	}

	res, err := gitclient.Run(ctx, s.runner, s.gitPath, gitclient.Spec{
		Dir: s.dir, Args: []string{"cat-file", "blob", rev}, ReadOnly: true,
	})
	if err != nil {
		return ObjectInfo{}, nil, err
	}
	if res.ExitCode != 0 {
		return ObjectInfo{}, nil, ErrMissing
	}
	return ObjectInfo{Type: "blob", Size: int64(len(res.Stdout))}, res.Stdout, nil
}

// Close stops both persistent processes. Idempotent.
func (s *Session) Close() {
	s.cancelSpawn()
	s.check.close()
	s.batch.close()
}
