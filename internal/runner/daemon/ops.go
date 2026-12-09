package daemon

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"sync"
	"time"

	"github.com/google/renameio/v2"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/xtaci/smux"
)

// Routed op limits.
const (
	opsFile      = "ops.json" // beside state.json, which a stopping daemon deletes
	maxOpLines   = 30         // output lines kept per op
	maxOpKeep    = 50         // finished ops kept
	maxOpQueued  = 200
	opRunTimeout = 30 * time.Minute
	maxOpPath    = 4096
	opSubBuffer  = 256
)

var (
	opRepoRe   = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$`)
	opBranchRe = regexp.MustCompile(`^[^\x00-\x20\x7f~^:?*\[\\-][^\x00-\x20\x7f~^:?*\[\\]{0,254}$`)
)

type opRec struct {
	Info proto.OpInfo
	Req  proto.RoutedOp
}

type opDoc struct {
	Next uint
	Ops  []opRec
}

// opQueue holds the routed ops of one daemon on disk and hands them to the desktop in order.
type opQueue struct {
	mu   sync.Mutex
	path string
	now  func() time.Time
	doc  opDoc
	subs map[uint]chan proto.Message
	wake chan struct{}
}

func openOpQueue(dir string, now func() time.Time) (*opQueue, error) {
	q := &opQueue{path: filepath.Join(dir, opsFile), now: now, subs: map[uint]chan proto.Message{}, wake: newOpWake()}
	b, err := os.ReadFile(q.path)
	switch {
	case errors.Is(err, os.ErrNotExist):
	case err != nil:
		return nil, err
	default:
		if err := json.Unmarshal(b, &q.doc); err != nil {
			return nil, fmt.Errorf("runner: %s: %w", opsFile, err)
		}
	}
	for i := range q.doc.Ops {
		// A daemon that died mid-op never saw its end; the desktop runs it again.
		if q.doc.Ops[i].Info.State == proto.OpRunning {
			q.doc.Ops[i].Info.State = proto.OpQueued
		}
	}
	return q, nil
}

// newOpWake returns the one-slot wake channel poke signals.
func newOpWake() chan struct{} { return make(chan struct{}, 1) }

func (q *opQueue) save() error {
	b, err := json.Marshal(&q.doc)
	if err != nil {
		return err
	}
	return renameio.WriteFile(q.path, b, 0o600)
}

func (q *opQueue) poke() {
	select {
	case q.wake <- struct{}{}:
	default:
	}
}

func (q *opQueue) find(id uint) *opRec {
	for i := range q.doc.Ops {
		if q.doc.Ops[i].Info.ID == id {
			return &q.doc.Ops[i]
		}
	}
	return nil
}

// add queues req and returns its id and the channel its steps and end arrive on.
func (q *opQueue) add(req proto.RoutedOp, offline bool) (uint, <-chan proto.Message, error) {
	q.mu.Lock()
	defer q.mu.Unlock()
	queued := 0
	for _, r := range q.doc.Ops {
		if r.Info.State == proto.OpQueued {
			queued++
		}
	}
	if queued >= maxOpQueued {
		return 0, nil, errors.New("runner: too many queued ops")
	}
	q.doc.Next++
	req.ID, req.Replayed = q.doc.Next, offline
	now := q.now().UnixMilli()
	req.QueuedMs = now
	q.doc.Ops = append(q.doc.Ops, opRec{
		Info: proto.OpInfo{ID: req.ID, Op: req.Op, Repo: req.Repo, Branch: req.Branch, State: proto.OpQueued, CreatedMs: now},
		Req:  req,
	})
	if err := q.save(); err != nil {
		q.doc.Ops = q.doc.Ops[:len(q.doc.Ops)-1]
		return 0, nil, err
	}
	ch := make(chan proto.Message, opSubBuffer)
	q.subs[req.ID] = ch
	return req.ID, ch, nil
}

func (q *opQueue) unsub(id uint) {
	q.mu.Lock()
	delete(q.subs, id)
	q.mu.Unlock()
}

// publish never blocks: a stalled reader loses step lines, never the end.
func (q *opQueue) publish(id uint, m proto.Message, final bool) {
	ch := q.subs[id]
	if ch == nil {
		return
	}
	select {
	case ch <- m:
	default:
		if final {
			<-ch
			ch <- m
		}
	}
}

// next marks the oldest queued op running and returns its request.
func (q *opQueue) next() (proto.RoutedOp, bool) {
	q.mu.Lock()
	defer q.mu.Unlock()
	for i := range q.doc.Ops {
		if r := &q.doc.Ops[i]; r.Info.State == proto.OpQueued {
			r.Info.State, r.Info.Lines = proto.OpRunning, nil
			_ = q.save()
			return r.Req, true
		}
	}
	return proto.RoutedOp{}, false
}

func (q *opQueue) step(id uint, line string) {
	q.mu.Lock()
	defer q.mu.Unlock()
	if r := q.find(id); r != nil {
		r.Info.Lines = append(r.Info.Lines, line)
		if over := len(r.Info.Lines) - maxOpLines; over > 0 {
			r.Info.Lines = r.Info.Lines[over:]
		}
	}
	q.publish(id, &proto.OpStep{Line: line}, false)
}

func (q *opQueue) finish(id uint, code int) {
	q.mu.Lock()
	defer q.mu.Unlock()
	if r := q.find(id); r != nil {
		r.Info.State, r.Info.Code, r.Info.DoneMs = proto.OpOK, code, q.now().UnixMilli()
		if code != 0 {
			r.Info.State = proto.OpFailed
		}
	}
	q.trim()
	_ = q.save()
	q.publish(id, &proto.OpDone{ID: id, Code: code}, true)
}

// trim drops the oldest finished ops past maxOpKeep.
func (q *opQueue) trim() {
	done := 0
	for _, r := range q.doc.Ops {
		if r.Info.State == proto.OpOK || r.Info.State == proto.OpFailed {
			done++
		}
	}
	out := q.doc.Ops[:0]
	for _, r := range q.doc.Ops {
		if (r.Info.State == proto.OpOK || r.Info.State == proto.OpFailed) && done > maxOpKeep {
			done--
			continue
		}
		out = append(out, r)
	}
	q.doc.Ops = out
}

// requeue puts a running op back, because the desktop link broke before the op ended.
func (q *opQueue) requeue(id uint) {
	q.mu.Lock()
	defer q.mu.Unlock()
	if r := q.find(id); r != nil && r.Info.State == proto.OpRunning {
		r.Info.State = proto.OpQueued
		r.Req.Replayed = true
		_ = q.save()
	}
	q.publish(id, &proto.OpDone{ID: id, Queued: true}, true)
}

// parkWaiters tells every kira-git still waiting that its op stays queued.
func (q *opQueue) parkWaiters() {
	q.mu.Lock()
	defer q.mu.Unlock()
	for id := range q.subs {
		if r := q.find(id); r != nil && r.Info.State == proto.OpQueued {
			q.publish(id, &proto.OpDone{ID: id, Queued: true}, true)
		}
	}
}

func (q *opQueue) list() []proto.OpInfo {
	q.mu.Lock()
	defer q.mu.Unlock()
	out := make([]proto.OpInfo, 0, len(q.doc.Ops))
	for _, r := range q.doc.Ops {
		out = append(out, r.Info)
	}
	return out
}

func checkRoutedOp(m *proto.RoutedOp) error {
	switch m.Op {
	case proto.OpPush, proto.OpPull, proto.OpFetch:
	default:
		return fmt.Errorf("kira-git: unknown op %q", m.Op)
	}
	if !opRepoRe.MatchString(m.Repo) || strings.Contains(m.Repo, "..") {
		return fmt.Errorf("kira-git: bad repo id %q", m.Repo)
	}
	for name, p := range map[string]string{"dir": m.Dir, "git dir": m.GitDir, "runner": m.Runner} {
		if !filepath.IsAbs(p) || len(p) > maxOpPath || strings.ContainsAny(p, " \t\r\n%") {
			return fmt.Errorf("kira-git: %s %q must be an absolute path without spaces", name, p)
		}
	}
	if m.Branch != "" && !opBranchRe.MatchString(m.Branch) {
		return fmt.Errorf("kira-git: bad branch %q", m.Branch)
	}
	if m.Op != proto.OpFetch && m.Branch == "" {
		return fmt.Errorf("kira-git: %s needs a branch", m.Op)
	}
	return nil
}

// routedOp serves one kira-git request: queue the op, then relay its steps until it ends. With no
// desktop linked it answers at once that the op is queued.
func (c *clientConn) routedOp(st *smux.Stream, m *proto.RoutedOp) {
	if err := checkRoutedOp(m); err != nil {
		replyErr(st, proto.CodeBadRequest, err)
		return
	}
	q := c.s.ops
	offline := c.s.desk.get() == nil
	id, sub, err := q.add(*m, offline)
	if err != nil {
		replyErr(st, proto.CodeInternal, err)
		return
	}
	defer q.unsub(id)
	if offline {
		_ = proto.WriteFrame(st, &proto.OpDone{ID: id, Queued: true})
		return
	}
	q.poke()
	for {
		select {
		case msg := <-sub:
			if proto.WriteFrame(st, msg) != nil {
				return
			}
			if _, end := msg.(*proto.OpDone); end {
				return
			}
		case <-c.ctx.Done():
			return
		}
	}
}

func (c *clientConn) opStatus(st *smux.Stream) {
	_ = proto.WriteFrame(st, &proto.OpList{Ops: c.s.ops.list()})
}

// opLoop hands queued ops to the desktop, one at a time and in order, whenever one is linked.
func (s *Server) opLoop() {
	defer s.wg.Done()
	for {
		select {
		case <-s.ctx.Done():
			return
		case <-s.ops.wake:
		}
		s.drainOps()
	}
}

func (s *Server) drainOps() {
	for s.ctx.Err() == nil {
		desk := s.desk.get()
		if desk == nil {
			s.ops.parkWaiters()
			return
		}
		req, ok := s.ops.next()
		if !ok || !s.runOp(desk, req) {
			return
		}
	}
}

// runOp sends req to the desktop and records what comes back. It reports false when the exchange
// broke; the op is then queued again and waits for the next link.
func (s *Server) runOp(desk *clientConn, req proto.RoutedOp) bool {
	ctx, cancel := context.WithTimeout(s.ctx, s.cfg.OpTimeout)
	defer cancel()
	ds, err := desk.mux.OpenStream()
	if err != nil {
		s.ops.requeue(req.ID)
		return false
	}
	defer ds.Close()
	defer context.AfterFunc(ctx, func() { _ = ds.Close() })()
	if proto.WriteFrame(ds, &req) != nil {
		s.ops.requeue(req.ID)
		return false
	}
	br := bufio.NewReader(ds)
	for {
		m, err := proto.ReadFrame(br)
		if err != nil {
			if errors.Is(ctx.Err(), context.DeadlineExceeded) {
				// A desktop that never answers would run the same op first forever: fail it.
				s.ops.step(req.ID, "runner: no answer from the desktop in "+s.cfg.OpTimeout.String())
				s.ops.finish(req.ID, 1)
				return true
			}
			s.ops.requeue(req.ID)
			return false
		}
		switch m := m.(type) {
		case *proto.OpStep:
			s.ops.step(req.ID, m.Line)
		case *proto.OpDone:
			s.ops.finish(req.ID, m.Code)
			return true
		case *proto.Error:
			s.ops.step(req.ID, "desktop: "+m.Message)
			s.ops.finish(req.ID, 1)
			return true
		}
	}
}
