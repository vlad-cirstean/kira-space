package gitsearch

import (
	"context"
	"errors"
	"fmt"
	"io"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// Deps is what Scan needs to spawn one process: logsession.Deps minus the Read gate, as the caller
// already runs inside entry.Repo.Read.
type Deps struct {
	Runner  gitclient.Runner
	GitPath string
	Dir     string
}

type Options struct {
	// Args is the full argv from porcelain.LogScanArgs(spec); a user pattern never reaches git.
	Args    []string
	Matcher *Matcher
	Limit   int
	Budget  time.Duration
}

type Hit struct {
	SHA         string
	Subject     string
	AuthorName  string
	AuthorEmail string
	AuthorTime  int64
	Fields      []Field
}

type Result struct {
	Hits []Hit
	// Total is exact: the scan runs to git's end regardless of Limit.
	Total     int
	Truncated bool
	Scanned   int
	Complete  bool
}

// DefaultScanBudget is the scan's wall-clock budget, checked after every record and while a read
// blocks.
const DefaultScanBudget = 5 * time.Second

const DefaultLimit = 200

const scanReadChunkSize = 64 * 1024

var errScanBudget = errors.New("gitsearch: scan budget exhausted")

// Scan runs one streaming, cancellable, time-boxed tail scan without buffering all stdout; not on
// logsession, whose paused walk cannot be read.
func Scan(ctx context.Context, deps Deps, opts Options) (Result, error) {
	limit := opts.Limit
	if limit <= 0 {
		limit = DefaultLimit
	}
	budget := opts.Budget
	if budget <= 0 {
		budget = DefaultScanBudget
	}

	opts.Matcher.setTimeout(budget)

	proc, err := deps.Runner.Start(ctx, deps.GitPath, gitclient.Spec{Dir: deps.Dir, Args: opts.Args, ReadOnly: true})
	if err != nil {
		return Result{}, err
	}

	result := Result{Complete: true}
	// splitter yields NUL-delimited fields, so grouper finds record boundaries by counting to
	// ScanFieldCount.
	splitter := porcelain.NewRecordSplitter(0)
	grouper := porcelain.NewFieldGrouper(porcelain.ScanFieldCount)
	deadline := time.Now().Add(budget)
	// expired wakes a read blocked while git emits nothing (a --date-order walk prints nothing
	// until done).
	timer := time.NewTimer(budget)
	defer timer.Stop()

	for {
		cont, roundErr := scanRound(ctx, proc, splitter, grouper, opts, limit, deadline, timer.C, &result)
		if roundErr != nil {
			return Result{}, roundErr
		}
		if !cont {
			break
		}
	}
	if !result.Complete {
		return result, nil
	}

	// git's failure (its stderr) outranks the partial record it left behind, as in
	// logsession.finishEOFLocked.
	var protoErr error
	if flushed := splitter.Flush(); len(flushed) > 0 {
		protoErr = fmt.Errorf("gitsearch: unterminated trailing field at EOF (%d bytes)", len(flushed))
	} else if pending := grouper.Flush(); len(pending) > 0 {
		protoErr = fmt.Errorf("gitsearch: unterminated trailing record at EOF (%d fields short of a full record)", len(pending))
	}
	res, waitErr := proc.Wait()
	if cerr := gitclient.Classify(ctx, opts.Args, res, waitErr); cerr != nil {
		return Result{}, cerr
	}
	if protoErr != nil {
		return Result{}, protoErr
	}
	result.Truncated = result.Total > len(result.Hits)
	return result, nil
}

func scanRound(ctx context.Context, proc gitclient.Process, splitter *porcelain.RecordSplitter, grouper *porcelain.FieldGrouper, opts Options, limit int, deadline time.Time, expired <-chan time.Time, result *Result) (bool, error) {
	chunk, readErr := readScanChunk(ctx, proc, expired)
	if len(chunk) > 0 {
		toks, splitErr := splitter.Push(chunk)
		if splitErr != nil {
			_ = proc.Close()
			return false, splitErr
		}
		for _, fields := range grouper.Push(toks) {
			result.Scanned++
			cr, perr := porcelain.ParseScanRecord(fields)
			if perr != nil {
				_ = proc.Close()
				return false, perr
			}
			fields, merr := opts.Matcher.MatchFields(CommitFields{
				SHA: cr.SHA, Subject: cr.Subject, Body: cr.Body,
				AuthorName: cr.Author.Name, AuthorEmail: cr.Author.Email,
				CommitterName: cr.Committer.Name, CommitterEmail: cr.Committer.Email,
			})
			if merr != nil {
				result.Complete = false
				result.Truncated = result.Total > len(result.Hits)
				_ = proc.Close()
				return false, nil
			}
			if len(fields) > 0 {
				result.Total++
				if len(result.Hits) < limit {
					result.Hits = append(result.Hits, Hit{
						SHA: cr.SHA, Subject: cr.Subject,
						AuthorName: cr.Author.Name, AuthorEmail: cr.Author.Email,
						AuthorTime: cr.Author.Timestamp, Fields: fields,
					})
				}
			}
			// A time-boxed scan stops rather than running to git's end: unlike Total past Limit, it
			// has not seen the rest.
			if time.Now().After(deadline) {
				result.Complete = false
				result.Truncated = result.Total > len(result.Hits)
				_ = proc.Close()
				return false, nil
			}
		}
	}
	if readErr != nil {
		if errors.Is(readErr, io.EOF) {
			return false, nil
		}
		if errors.Is(readErr, errScanBudget) {
			result.Complete = false
			result.Truncated = result.Total > len(result.Hits)
			return false, nil
		}
		if ctx.Err() != nil {
			// A caller cancellation is classified via gitclient.Classify like every read, so error
			// mapping sees Cancelled; readScanChunk already killed the child.
			return false, gitclient.Classify(ctx, opts.Args, gitclient.Result{}, readErr)
		}
		_ = proc.Close()
		return false, readErr
	}
	return true, nil
}

// readScanChunk reads one raw chunk off proc's stdout; a cancelled ctx kills the child and returns
// promptly.
func readScanChunk(ctx context.Context, proc gitclient.Process, expired <-chan time.Time) ([]byte, error) {
	type readResult struct {
		b   []byte
		err error
	}
	stdout := proc.Stdout()
	ch := make(chan readResult, 1)
	go func() {
		buf := make([]byte, scanReadChunkSize)
		n, err := stdout.Read(buf)
		ch <- readResult{b: buf[:n], err: err}
	}()
	select {
	case r := <-ch:
		return r.b, r.err
	case <-ctx.Done():
		_ = proc.Close()
		return nil, ctx.Err()
	case <-expired:
		_ = proc.Close()
		return nil, errScanBudget
	}
}
