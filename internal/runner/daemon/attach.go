package daemon

import (
	"bufio"
	"context"
	"errors"
	"io"
	"sort"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

var (
	// ErrSuperseded ends an Attach that a newer Attach for the same session replaced.
	ErrSuperseded = errors.New("runner: attach superseded")
	// ErrStale ends an Attach that an older link of the same client sent after a newer one.
	ErrStale = errors.New("runner: stale attach")
	// ErrAhead ends an Attach whose FromSeq is past the journal.
	ErrAhead = errors.New("runner: attach from a seq the journal never reached")
)

// detachGrace bounds the writes of a stream that was cancelled: a consumer that stopped reading
// must not pin the goroutine.
const detachGrace = 2 * time.Second

// batchMax bounds the records one tail read hands the sender.
const batchMax = 256

type deadliner interface{ SetWriteDeadline(time.Time) error }

// Attach streams the session's records from seq from to w, as Record frames: first what the
// journal holds, then live records as they become durable. Only durable records are sent, so a
// client never holds a record whose seq a crashed daemon would reuse. A second Attach for the
// session supersedes this one: it ends with ErrSuperseded after a Detached frame. The call
// returns nil after the exit record and a Detached{exited} frame, or when ctx ends with its own
// error; a write error ends it too.
func (s *Session) Attach(ctx context.Context, w io.Writer, from uint64) error {
	return s.AttachAs(ctx, w, from, "", 0)
}

// AttachAs is Attach for a client that names itself: an attach from the same owner on an older
// link gen than the last one accepted is stale, a leftover of a link that died before this frame
// was read. It ends with ErrStale and leaves the live attach alone.
func (s *Session) AttachAs(ctx context.Context, w io.Writer, from uint64, owner string, gen uint64) error {
	ctx, cancel := context.WithCancelCause(ctx)
	defer cancel(nil)
	a := &attachment{cancel: cancel}
	s.mu.Lock()
	if owner != "" && owner == s.seenOwner && gen < s.seenGen {
		s.mu.Unlock()
		return ErrStale
	}
	s.seenOwner, s.seenGen = owner, gen
	if s.att != nil {
		s.att.cancel(ErrSuperseded)
	}
	s.att = a
	s.mu.Unlock()
	defer func() {
		s.mu.Lock()
		if s.att == a {
			s.att = nil
		}
		s.mu.Unlock()
	}()
	if d, ok := w.(deadliner); ok {
		defer context.AfterFunc(ctx, func() { _ = d.SetWriteDeadline(time.Now().Add(detachGrace)) })()
	}

	bw := bufio.NewWriterSize(w, 32<<10)
	err := s.stream(ctx, bw, max(from, 1))
	if cause := context.Cause(ctx); errors.Is(cause, ErrSuperseded) {
		_ = s.sendDetached(bw, proto.DetachSuperseded)
		return ErrSuperseded
	}
	if errors.Is(err, ErrAhead) {
		_ = s.sendDetached(bw, proto.DetachAhead)
	}
	return err
}

func (s *Session) sendDetached(bw *bufio.Writer, reason string) error {
	if err := proto.WriteFrame(bw, &proto.Detached{Session: s.id, Reason: reason}); err != nil {
		return err
	}
	return bw.Flush()
}

func (s *Session) stream(ctx context.Context, bw *bufio.Writer, next uint64) error {
	// skipBelow is the repaint cut: once a retention gap is sent, output older than it stays out
	// of every later batch too, however the batches split.
	var skipBelow uint64
	for {
		recs, limit, wake, state := s.pending(next)
		switch state {
		case pendingAhead:
			return ErrAhead
		case pendingDone:
			return s.sendDetached(bw, proto.DetachExited)
		case pendingWait:
			select {
			case <-wake:
				continue
			case <-ctx.Done():
				return context.Cause(ctx)
			}
		case pendingJournal:
			var err error
			if next, err = s.replay(ctx, bw, next, limit, &skipBelow); err != nil {
				return err
			}
		case pendingTail:
			for _, r := range recs {
				if r.Kind == journal.KindOutput && r.Seq < skipBelow {
					continue
				}
				if err := s.send(bw, r); err != nil {
					return err
				}
			}
			next = recs[len(recs)-1].Seq + 1
		}
		if err := bw.Flush(); err != nil {
			return err
		}
		if ctx.Err() != nil {
			return context.Cause(ctx)
		}
	}
}

type pendingState int

const (
	pendingWait    pendingState = iota // nothing durable past next yet
	pendingTail                        // recs come from memory
	pendingJournal                     // read the journal up to limit
	pendingDone                        // everything through exit was delivered
	pendingAhead                       // next is past the journal
)

// pending is the handoff between replay and live: under the lock it fixes the durable mark, and
// everything at or below it is served from the tail when the tail still covers next, else from the
// journal. Records above the mark wait for the next flush.
func (s *Session) pending(next uint64) (recs []journal.Record, limit uint64, wake <-chan struct{}, st pendingState) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if next > s.last+1 {
		return nil, 0, nil, pendingAhead
	}
	if next > s.durable {
		if s.exited && s.durable >= s.last {
			return nil, 0, nil, pendingDone
		}
		return nil, 0, s.wake, pendingWait
	}
	if len(s.tail) == 0 || next < s.tail[0].Seq {
		return nil, s.durable, nil, pendingJournal
	}
	i := sort.Search(len(s.tail), func(i int) bool { return s.tail[i].Seq >= next })
	end := i
	for end < len(s.tail) && end-i < batchMax && s.tail[end].Seq <= s.durable {
		end++
	}
	if end == i {
		return nil, s.durable, nil, pendingJournal
	}
	return append([]journal.Record(nil), s.tail[i:end]...), 0, nil, pendingTail
}

// repaintFrom is the seq of the oldest output record in the tail: the window a retention-gapped
// attach repaints from. Zero when the tail holds no output.
func (s *Session) repaintFrom() uint64 {
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, r := range s.tail {
		if r.Kind == journal.KindOutput {
			return r.Seq
		}
	}
	return 0
}

// replay sends journal records in [next, limit] and returns the next seq to serve. When retention
// deleted output the client has not seen, it sends the gap and then only the output still in the
// tail (the repaint window), not the whole retained history. Events always go out in full.
func (s *Session) replay(ctx context.Context, bw *bufio.Writer, next, limit uint64, skipBelow *uint64) (uint64, error) {
	rd, err := s.j.Read(next)
	if err != nil {
		return next, err
	}
	defer rd.Close()
	repaint := s.repaintFrom()
	for {
		rec, err := rd.Next()
		if errors.Is(err, io.EOF) || (err == nil && rec.Seq > limit) {
			return limit + 1, nil
		}
		if err != nil {
			return next, err
		}
		if err := ctx.Err(); err != nil {
			return next, context.Cause(ctx)
		}
		switch rec.Kind {
		case journal.KindGap:
			if g, derr := journal.DecodeGap(rec.Payload); derr == nil && g.Reason == journal.GapRetention && repaint > g.To+1 {
				g.To, *skipBelow = repaint-1, repaint
				rec.Payload = journal.EncodeGap(g)
			}
		case journal.KindOutput:
			if rec.Seq < *skipBelow {
				continue
			}
		}
		if err := s.send(bw, rec); err != nil {
			return next, err
		}
	}
}

func (s *Session) send(bw *bufio.Writer, r journal.Record) error {
	return proto.WriteFrame(bw, &proto.Record{Session: s.id, Kind: uint8(r.Kind), Seq: r.Seq, Payload: r.Payload})
}
