package ade

import (
	"context"
	"fmt"
	"log/slog"
	"strings"
	"sync"
	"time"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
)

// Would this branch conflict if rebased onto its latest base: `git merge-tree --write-tree`
// decides. Failures retry with backoff, never cached as clean.

const (
	rebaseCacheCap    = 512
	rebaseConcurrency = 4
	rebaseRetryBase   = 5 * time.Second
	pairCheckRetries  = 3

	conflictChecking = "checking"
	conflictDone     = "done"
	conflictFailed   = "failed"
)

type rebaseKey struct{ BaseTip, Tip string }

type rebaseCache = ttlcache.Cache[rebaseKey, []string]

func newRebaseCache() *rebaseCache {
	c := ttlcache.New[rebaseKey, []string](ttlcache.WithCapacity[rebaseKey, []string](rebaseCacheCap))
	return c
}

type rebaseState struct {
	Check  string // conflictChecking | conflictDone | conflictFailed
	Paths  []string
	Reason string // set only when Check == conflictFailed
}

type rebaseJob struct {
	repoID  string
	key     rebaseKey
	cache   *rebaseCache
	run     func(ctx context.Context, baseTip, tip string) ([]string, error)
	branch  string
	base    string
	retries int
}

// checkFailure is a recorded failed job; a non-zero retryAt means a retry is pending: checking
// until then, unknown after.
type checkFailure struct {
	reason   string
	at       time.Time
	attempts int
	retryAt  time.Time
}

type jobID struct {
	repoID string
	key    rebaseKey
}

type rebaseChecker struct {
	ctx       context.Context
	gitStatus func(context.Context) gitclient.GitStatus
	onDone    func(repoID string)
	sem       chan struct{}

	mu        sync.Mutex
	inflight  map[jobID]chan struct{}
	failed    map[jobID]checkFailure
	closed    bool
	retryBase time.Duration
	now       func() time.Time // nil is time.Now; a test steers the retry due times
	wg        sync.WaitGroup   // running checks; close waits for them
}

func newRebaseChecker(ctx context.Context, gitStatus func(context.Context) gitclient.GitStatus, onDone func(repoID string)) *rebaseChecker {
	return &rebaseChecker{
		ctx: ctx, gitStatus: gitStatus, onDone: onDone,
		sem:      make(chan struct{}, rebaseConcurrency),
		inflight: map[jobID]chan struct{}{},
		failed:   map[jobID]checkFailure{},
	}
}

func (c *rebaseChecker) clock() time.Time {
	if c.now != nil {
		return c.now()
	}
	return time.Now()
}

// peek reports the current state without starting work; ok is false when nothing is cached, running
// or failed.
func (c *rebaseChecker) peek(repoID string, cache *rebaseCache, key rebaseKey) (rebaseState, bool) {
	if it := cache.Get(key); it != nil {
		paths := it.Value()
		return rebaseState{Check: conflictDone, Paths: paths}, true
	}
	id := jobID{repoID, key}
	c.mu.Lock()
	defer c.mu.Unlock()
	if _, running := c.inflight[id]; running {
		return rebaseState{Check: conflictChecking, Paths: []string{}}, true
	}
	if f, bad := c.failed[id]; bad {
		if !f.retryAt.IsZero() {
			if c.clock().Before(f.retryAt) {
				return rebaseState{Check: conflictChecking, Paths: []string{}}, true
			}
			return rebaseState{}, false // retry due: the caller requests again
		}
		return rebaseState{Check: conflictFailed, Paths: []string{}, Reason: f.reason}, true
	}
	return rebaseState{}, false
}

func (c *rebaseChecker) forgetFailures(repoID string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	for id := range c.failed {
		if id.repoID == repoID {
			delete(c.failed, id)
		}
	}
}

// request starts the check unless cached or running; the returned channel closes when the result or
// failure is recorded.
func (c *rebaseChecker) request(j rebaseJob) <-chan struct{} {
	start := time.Now()
	if it := j.cache.Get(j.key); it != nil {
		paths := it.Value()
		logRebase(j, "cached", len(paths), "", true, start)
		done := make(chan struct{})
		close(done)
		return done
	}
	id := jobID{j.repoID, j.key}
	c.mu.Lock()
	if done, running := c.inflight[id]; running {
		c.mu.Unlock()
		return done
	}
	done := make(chan struct{})
	if c.closed {
		c.mu.Unlock()
		close(done)
		return done
	}
	c.inflight[id] = done
	prior := c.failed[id].attempts
	delete(c.failed, id)
	c.wg.Add(1)
	c.mu.Unlock()

	go func() {
		defer c.wg.Done()
		paths, err := c.execute(j)
		c.mu.Lock()
		delete(c.inflight, id)
		if err != nil {
			c.recordFailure(id, j, err, prior+1)
		} else {
			j.cache.Set(j.key, paths, ttlcache.DefaultTTL)
		}
		c.mu.Unlock()
		if err != nil {
			logRebase(j, "failed", 0, err.Error(), false, start)
		} else {
			logRebase(j, "ok", len(paths), "", false, start)
		}
		close(done)
		if c.onDone != nil {
			c.onDone(id.repoID)
		}
	}()
	return done
}

// recordFailure stores a failed job, schedules its retry if allowed, and bounds the map by dropping
// the oldest. Caller holds c.mu.
func (c *rebaseChecker) recordFailure(id jobID, j rebaseJob, err error, attempts int) {
	f := checkFailure{reason: err.Error(), at: c.clock(), attempts: attempts}
	if attempts <= j.retries && !c.closed {
		base := c.retryBase
		if base <= 0 {
			base = rebaseRetryBase
		}
		delay := base << (2 * (attempts - 1))
		f.retryAt = f.at.Add(delay)
		time.AfterFunc(delay, func() {
			c.mu.Lock()
			closed := c.closed
			c.mu.Unlock()
			if !closed && c.onDone != nil {
				c.onDone(id.repoID) // rebuild the board so its next pair pass retries
			}
		})
	}
	c.failed[id] = f
	for len(c.failed) > rebaseCacheCap {
		var oldest jobID
		var at time.Time
		for k, v := range c.failed {
			if at.IsZero() || v.at.Before(at) {
				oldest, at = k, v.at
			}
		}
		delete(c.failed, oldest)
	}
}

func (c *rebaseChecker) close() {
	c.mu.Lock()
	c.closed = true
	c.mu.Unlock()
	c.wg.Wait()
}

func mergeTreeRun(entry *gitsession.RepoEntry) func(ctx context.Context, baseTip, tip string) ([]string, error) {
	return func(ctx context.Context, baseTip, tip string) ([]string, error) {
		pred, err := entry.MergeTreeConflicts(ctx, baseTip, tip)
		if err != nil {
			return nil, err
		}
		return pred.Paths, nil
	}
}

func (c *rebaseChecker) execute(j rebaseJob) ([]string, error) {
	select {
	case c.sem <- struct{}{}:
		defer func() { <-c.sem }()
	case <-c.ctx.Done():
		return nil, c.ctx.Err()
	}
	if st := c.gitStatus(c.ctx); st.Kind != "ok" {
		return nil, fmt.Errorf("%s", gitUnusableReason(st))
	}
	paths, err := j.run(c.ctx, j.key.BaseTip, j.key.Tip)
	if err != nil {
		return nil, fmt.Errorf("%s", firstLine(err.Error()))
	}
	if paths == nil {
		paths = []string{}
	}
	return paths, nil
}

func gitUnusableReason(st gitclient.GitStatus) string {
	if st.Kind == "tooOld" {
		return fmt.Sprintf("git %s is older than %s; merge-tree --write-tree needs %s", st.Detected, st.Required, st.Required)
	}
	if st.Reason != "" {
		return st.Reason
	}
	return "git not found"
}

func firstLine(s string) string {
	s = strings.TrimSpace(s)
	if i := strings.IndexByte(s, '\n'); i >= 0 {
		return s[:i]
	}
	return s
}

func logRebase(j rebaseJob, outcome string, conflicts int, reason string, cached bool, start time.Time) {
	result := "clean"
	switch {
	case outcome == "failed":
		result = "failed"
	case conflicts > 0:
		result = fmt.Sprintf("conflicts(%d)", conflicts)
	}
	attrs := []any{"repo", j.repoID, "branch", j.branch, "base", j.base, "baseTip", gitclient.ShortSHA(j.key.BaseTip),
		"tip", gitclient.ShortSHA(j.key.Tip), "result", result, "cached", cached, "ms", time.Since(start).Milliseconds()}
	rebaseLog := slog.With("scope", "ade")
	if outcome == "failed" {
		rebaseLog.Warn("ade rebase check", append(attrs, "reason", reason)...)
		return
	}
	rebaseLog.Info("ade rebase check", attrs...)
}
