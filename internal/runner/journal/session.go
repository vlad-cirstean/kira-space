package journal

import (
	"context"
	"errors"
	"io"
	"path/filepath"
	"sync"
	"time"

	"github.com/cenkalti/backoff/v5"
)

// Session defaults.
const (
	DefaultOutputRetain = 8 << 20
	DefaultSyncInterval = 200 * time.Millisecond
	defaultRetryInitial = 100 * time.Millisecond
	defaultRetryMax     = 5 * time.Second
)

// SessionOptions configure one session journal.
type SessionOptions struct {
	FS          FS    // default OS
	SegmentSize int64 // default DefaultSegmentSize
	// OutputRetain bounds output kept per session: the newest segments holding at least this
	// many bytes. Zero means DefaultOutputRetain, negative means unlimited.
	OutputRetain int64
	// SyncInterval batches fsync of output and line records. Zero means DefaultSyncInterval,
	// negative disables the background syncer (callers use Sync).
	SyncInterval time.Duration
	// RetryInitial and RetryMax bound the AppendWait backoff while the disk is full.
	RetryInitial, RetryMax time.Duration
	// OnPause is called with true when AppendWait first meets a full disk and with false once
	// space returns or the wait is abandoned. The daemon uses it to surface the pause.
	OnPause func(paused bool)
}

// Recovery is what OpenSession repaired.
type Recovery struct{ Output, Events RecoverReport }

// Session is the journal of one agent session: an output log capped by retention and an events
// log with no cap. Both share one dense seq space starting at 1.
type Session struct {
	dir string
	opt SessionOptions
	out *Log
	evt *Log

	mu   sync.Mutex // serializes appends and snapshots; guards next, lost, syncErr
	next uint64
	lost uint64 // bytes dropped while the disk was full, announced by the next gap

	syncErr  error
	recovery Recovery
	stop     chan struct{}
	done     chan struct{}
	closing  sync.Once
}

// OpenSession opens or creates the session journal in dir and recovers it. Each log that lost
// records to mid-file corruption gets one gap{corrupt} record.
func OpenSession(dir string, opt SessionOptions) (*Session, error) {
	if opt.FS == nil {
		opt.FS = OS
	}
	retain := opt.OutputRetain
	switch {
	case retain == 0:
		retain = DefaultOutputRetain
	case retain < 0:
		retain = 0
	}
	s := &Session{dir: dir, opt: opt, stop: make(chan struct{}), done: make(chan struct{})}
	var err error
	var outRep, evtRep RecoverReport
	s.out, outRep, err = OpenLog(filepath.Join(dir, "output"), LogOptions{FS: opt.FS, SegmentSize: opt.SegmentSize, Retain: retain})
	if err != nil {
		return nil, err
	}
	s.evt, evtRep, err = OpenLog(filepath.Join(dir, "events"), LogOptions{FS: opt.FS, SegmentSize: opt.SegmentSize})
	if err != nil {
		return nil, errors.Join(err, s.out.Close())
	}
	s.recovery = Recovery{Output: outRep, Events: evtRep}
	s.next = max(s.out.LastSeq(), s.evt.LastSeq()) + 1
	if t, ok := s.out.trimmed(); ok {
		s.next = max(s.next, t.To+1)
	}
	for _, rep := range []RecoverReport{outRep, evtRep} {
		if !rep.Corrupt {
			continue
		}
		g := Gap{Reason: GapCorrupt, Bytes: uint64(rep.TruncatedBytes)}
		if _, err := s.appendLocked(KindGap, EncodeGap(g)); err != nil {
			return nil, errors.Join(err, s.out.Close(), s.evt.Close())
		}
	}
	if opt.SyncInterval >= 0 {
		go s.syncLoop(cmpOr(opt.SyncInterval, DefaultSyncInterval))
	} else {
		close(s.done)
	}
	return s, nil
}

func cmpOr[T comparable](v, def T) T {
	var zero T
	if v == zero {
		return def
	}
	return v
}

// Recovery reports what OpenSession repaired.
func (s *Session) Recovery() Recovery { return s.recovery }

// LastSeq is the seq of the newest record, 0 when empty.
func (s *Session) LastSeq() uint64 {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.next - 1
}

func (s *Session) logFor(k Kind) *Log {
	if k == KindOutput {
		return s.out
	}
	return s.evt
}

// appendLocked assigns the next seq and writes. A failed write consumes no seq. Pending disk
// loss is announced first, so the gap precedes the record that follows the loss.
func (s *Session) appendLocked(kind Kind, payload []byte) (uint64, error) {
	if s.lost > 0 {
		g := Record{Kind: KindGap, Seq: s.next, Payload: EncodeGap(Gap{Reason: GapDisk, Bytes: s.lost})}
		if err := s.evt.Append(g); err != nil {
			return 0, err
		}
		s.next++
		s.lost = 0
	}
	seq := s.next
	if err := s.logFor(kind).Append(Record{Kind: kind, Seq: seq, Payload: payload}); err != nil {
		return 0, err
	}
	s.next++
	return seq, nil
}

func (s *Session) write(kind Kind, payload []byte) (uint64, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.appendLocked(kind, payload)
}

// durable reports whether kind must be on disk before the call returns.
func durable(k Kind) bool { return k == KindHook || k == KindExit }

// Append writes one record and returns its seq. Hook and exit records are fsynced before it
// returns; output and line records are fsynced by the background syncer. On error the record
// is not in the journal and no seq was used, except when only the final fsync failed: then the
// returned seq is non-zero and the record is written but not durable.
func (s *Session) Append(kind Kind, payload []byte) (uint64, error) {
	seq, err := s.write(kind, payload)
	if err != nil {
		return 0, err
	}
	if durable(kind) {
		return seq, s.logFor(kind).Sync()
	}
	return seq, nil
}

// AppendWait is Append for a reader of a child process: while the disk is full it blocks and
// retries with backoff, so the caller stops reading and the child blocks on its own write
// and nothing is lost. If ctx ends first the record is dropped and counted; the next
// successful append is preceded by gap{disk}. Errors other than a full disk return at once.
func (s *Session) AppendWait(ctx context.Context, kind Kind, payload []byte) (uint64, error) {
	var seq uint64
	full, err := s.retryDisk(ctx, func() error {
		var err error
		seq, err = s.write(kind, payload)
		return err
	})
	if err != nil {
		if full {
			s.mu.Lock()
			s.lost += uint64(len(payload))
			s.mu.Unlock()
		}
		return 0, err
	}
	if durable(kind) {
		if _, err := s.retryDisk(ctx, s.logFor(kind).Sync); err != nil {
			return seq, err
		}
	}
	return seq, nil
}

// retryDisk runs op until it succeeds, retrying only on a full disk. full reports whether a
// full disk was seen, so the caller knows a failure came from it.
func (s *Session) retryDisk(ctx context.Context, op func() error) (full bool, err error) {
	paused := false
	b := &backoff.ExponentialBackOff{
		InitialInterval:     cmpOr(s.opt.RetryInitial, defaultRetryInitial),
		RandomizationFactor: 0.3,
		Multiplier:          2,
		MaxInterval:         cmpOr(s.opt.RetryMax, defaultRetryMax),
	}
	_, err = backoff.Retry(ctx, func() (struct{}, error) {
		err := op()
		switch {
		case err == nil:
			return struct{}{}, nil
		case !IsDiskFull(err):
			return struct{}{}, backoff.Permanent(err)
		}
		full = true
		if !paused {
			paused = true
			if s.opt.OnPause != nil {
				s.opt.OnPause(true)
			}
		}
		return struct{}{}, err
	}, backoff.WithBackOff(b), backoff.WithMaxElapsedTime(0))
	if paused && s.opt.OnPause != nil {
		s.opt.OnPause(false)
	}
	return full, err
}

// Sync fsyncs both logs.
func (s *Session) Sync() error { return errors.Join(s.out.Sync(), s.evt.Sync()) }

func (s *Session) syncLoop(every time.Duration) {
	defer close(s.done)
	t := time.NewTicker(every)
	defer t.Stop()
	for {
		select {
		case <-s.stop:
			return
		case <-t.C:
			if err := s.Sync(); err != nil && !errors.Is(err, ErrClosed) {
				s.mu.Lock()
				s.syncErr = err
				s.mu.Unlock()
			}
		}
	}
}

// Close stops the syncer, syncs and closes both logs. It returns a batched fsync failure the
// syncer met earlier.
func (s *Session) Close() error {
	var err error
	s.closing.Do(func() {
		close(s.stop)
		<-s.done
		s.mu.Lock()
		err = s.syncErr
		s.mu.Unlock()
		err = errors.Join(err, s.out.Close(), s.evt.Close())
	})
	return err
}

// Remove closes the session and deletes its journal.
func (s *Session) Remove() error {
	err := s.Close()
	for _, d := range []string{"output", "events"} {
		dir := filepath.Join(s.dir, d)
		ents, rerr := s.opt.FS.ReadDir(dir)
		if rerr != nil {
			continue
		}
		for _, e := range ents {
			err = errors.Join(err, s.opt.FS.Remove(filepath.Join(dir, e.Name())))
		}
		err = errors.Join(err, s.opt.FS.Remove(dir))
	}
	return errors.Join(err, s.opt.FS.Remove(s.dir))
}

// Reader streams a session's records in seq order: events, output and the retention gap
// merged. It sees the records committed when it was created.
type Reader struct {
	srcs    [3]*source
	closers []io.Closer
}

type source struct {
	next func() (Record, error)
	head Record
	live bool
	err  error // sticky; io.EOF once drained
}

func (s *source) fill() error {
	if s.live {
		return nil
	}
	if s.err != nil {
		if errors.Is(s.err, io.EOF) {
			return nil
		}
		return s.err
	}
	s.head, s.err = s.next()
	s.live = s.err == nil
	if errors.Is(s.err, io.EOF) {
		return nil
	}
	return s.err
}

// Read opens a reader at the first record with seq >= from. When retention deleted output the
// client has not seen, the stream carries a gap{retention} record with Seq = the newest lost
// output seq, in order among the surviving records.
func (s *Session) Read(from uint64) (*Reader, error) {
	from = max(from, 1)
	s.mu.Lock()
	defer s.mu.Unlock()
	or, err := s.out.reader(from, true)
	if err != nil {
		return nil, err
	}
	er, err := s.evt.reader(from, false)
	if err != nil {
		return nil, errors.Join(err, or.Close())
	}
	srcs := [3]*source{{next: or.Next}, {next: er.Next}, {next: func() (Record, error) { return Record{}, io.EOF }}}
	if or.hasT && from <= or.trim.To {
		g := Record{Kind: KindGap, Seq: or.trim.To, Payload: EncodeGap(Gap{Reason: GapRetention, From: or.trim.From, To: or.trim.To})}
		sent := false
		srcs[2].next = func() (Record, error) {
			if sent {
				return Record{}, io.EOF
			}
			sent = true
			return g, nil
		}
	}
	return &Reader{srcs: srcs, closers: []io.Closer{or, er}}, nil
}

// Next returns the next record in seq order, or io.EOF at the end of the snapshot.
func (r *Reader) Next() (Record, error) {
	var best *source
	for _, s := range r.srcs {
		if err := s.fill(); err != nil {
			return Record{}, err
		}
		if s.live && (best == nil || s.head.Seq < best.head.Seq) {
			best = s
		}
	}
	if best == nil {
		return Record{}, io.EOF
	}
	best.live = false
	return best.head, nil
}

// Close releases the reader's files.
func (r *Reader) Close() error {
	var err error
	for _, c := range r.closers {
		err = errors.Join(err, c.Close())
	}
	return err
}
