package runnertest

import (
	"context"
	"fmt"
	"io"
	"math/rand/v2"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// Kind is one link fault.
type Kind int

const (
	KindNone      Kind = iota
	KindCut            // close the link in the middle of a frame
	KindTruncate       // swallow the rest of one write, then close: the peer sees a cut frame
	KindHalfClose      // close the write side only
	KindPartition      // block both directions for Hold, then resume or drop
	KindFlip           // flip one byte
)

func (k Kind) String() string {
	return [...]string{"none", "cut", "truncate", "halfclose", "partition", "flip"}[k]
}

// Plan is the one fault a link carries. Jitter and ReadRate shape every operation on the link.
type Plan struct {
	Kind    Kind
	OnWrite bool          // the fault fires in the client's write direction, else its read direction
	After   int           // bytes through that direction before it fires (the flipped offset for KindFlip)
	Hold    time.Duration // KindPartition: how long both directions block
	Drop    bool          // KindPartition: close the link when the hold ends
	Jitter  time.Duration // each operation sleeps a random 0..Jitter first
	// ReadRate caps the client's read speed in bytes per second; zero is unlimited.
	ReadRate int
}

func (p Plan) String() string {
	return fmt.Sprintf("%s onWrite=%t after=%d hold=%s drop=%t jitter=%s rate=%d",
		p.Kind, p.OnWrite, p.After, p.Hold, p.Drop, p.Jitter, p.ReadRate)
}

// Limits on where a random plan places its fault: the byte count a short session moves in each
// direction. Faults beyond what the session sends simply never fire.
const (
	writeSpan = 384
	readSpan  = 2048
)

// RandomPlan draws a plan of kind from r.
func RandomPlan(r *rand.Rand, k Kind) Plan {
	p := Plan{Kind: k, OnWrite: r.IntN(2) == 0}
	if k == KindHalfClose || k == KindTruncate {
		p.OnWrite = true
	}
	p.After = r.IntN(readSpan)
	if p.OnWrite {
		p.After = r.IntN(writeSpan)
	}
	if k == KindPartition {
		p.Hold = time.Duration(10+r.IntN(190)) * time.Millisecond
		p.Drop = r.IntN(2) == 0
	}
	return p
}

type closeWriter interface{ CloseWrite() error }

// Conn is a transport.Link with one planned fault.
type Conn struct {
	transport.Link
	plan Plan

	mu    sync.Mutex
	r     *rand.Rand
	read  int
	wrote int
	fired bool
	halfW bool      // write side closed
	until time.Time // partition: both directions block until then
}

// Wrap puts plan on link. r seeds the jitter.
func Wrap(link transport.Link, plan Plan, r *rand.Rand) *Conn {
	return &Conn{Link: link, plan: plan, r: r}
}

// pause waits out a partition, then sleeps the operation's jitter.
func (c *Conn) pause() {
	c.mu.Lock()
	d := time.Until(c.until)
	if c.plan.Jitter > 0 {
		d = max(d, 0) + time.Duration(c.r.Int64N(int64(c.plan.Jitter)+1))
	}
	c.mu.Unlock()
	if d > 0 {
		time.Sleep(d)
	}
}

// fire reports whether the fault triggers now for a direction that has moved n bytes after this
// operation (before: n minus the operation's size).
func (c *Conn) fire(write bool, before, size int) bool {
	if c.fired || c.plan.Kind == KindNone || c.plan.OnWrite != write {
		return false
	}
	if c.plan.Kind == KindFlip {
		return c.plan.After >= before && c.plan.After < before+size
	}
	return before+size > c.plan.After
}

func (c *Conn) Read(p []byte) (int, error) {
	c.pause()
	lim := len(p)
	if c.plan.ReadRate > 0 {
		lim = min(lim, max(1, c.plan.ReadRate/10))
	}
	n, err := c.Link.Read(p[:lim])
	if c.plan.ReadRate > 0 && n > 0 {
		time.Sleep(time.Duration(n) * time.Second / time.Duration(c.plan.ReadRate))
	}
	if n == 0 {
		return n, err
	}
	c.mu.Lock()
	before := c.read
	c.read += n
	hit := c.fire(false, before, n)
	if hit {
		c.fired = true
	}
	c.mu.Unlock()
	if !hit {
		return n, err
	}
	switch c.plan.Kind {
	case KindCut, KindTruncate, KindHalfClose:
		_ = c.Link.Close()
	case KindPartition:
		c.partition()
	case KindFlip:
		p[c.plan.After-before] ^= 0x5a
	}
	return n, err
}

func (c *Conn) Write(p []byte) (int, error) {
	c.pause()
	c.mu.Lock()
	if c.halfW {
		c.mu.Unlock()
		return 0, io.ErrClosedPipe
	}
	before := c.wrote
	c.wrote += len(p)
	hit := c.fire(true, before, len(p))
	if hit {
		c.fired = true
	}
	c.mu.Unlock()
	if !hit {
		return c.Link.Write(p)
	}
	k := max(0, min(len(p), c.plan.After-before))
	switch c.plan.Kind {
	case KindCut:
		n, _ := c.Link.Write(p[:k])
		_ = c.Link.Close()
		return n, io.ErrClosedPipe
	case KindTruncate:
		_, _ = c.Link.Write(p[:k])
		_ = c.Link.Close()
		return len(p), nil
	case KindHalfClose:
		n, _ := c.Link.Write(p[:k])
		c.mu.Lock()
		c.halfW = true
		c.mu.Unlock()
		if cw, ok := c.Link.(closeWriter); ok {
			_ = cw.CloseWrite()
		} else {
			_ = c.Link.Close()
		}
		return n, io.ErrClosedPipe
	case KindPartition:
		n, err := c.Link.Write(p[:k])
		if err != nil {
			return n, err
		}
		c.partition()
		m, err := c.Link.Write(p[k:])
		return n + m, err
	case KindFlip:
		q := append([]byte(nil), p...)
		q[c.plan.After-before] ^= 0x5a
		return c.Link.Write(q)
	}
	return c.Link.Write(p)
}

// partition blocks the calling direction for Hold; the other direction blocks as it next acts.
func (c *Conn) partition() {
	c.mu.Lock()
	c.until = time.Now().Add(c.plan.Hold)
	c.mu.Unlock()
	time.Sleep(c.plan.Hold)
	if c.plan.Drop {
		_ = c.Link.Close()
	}
}

// Transport hands out links wrapped with the plan Plans returns for each dial.
type Transport struct {
	Inner transport.Transport
	// Plans gives the plan of the n-th dial, counted from 0. Nil means every link is clean.
	Plans func(n int) Plan
	// Seed seeds jitter.
	Seed uint64

	mu    sync.Mutex
	dials int
	links []*Conn
}

// Faulty is a Transport whose first n dials carry a random fault of one of kinds; later dials are
// clean, so a session always converges. jitter applies to every link.
func Faulty(inner transport.Transport, r *rand.Rand, n int, jitter time.Duration, kinds ...Kind) *Transport {
	var mu sync.Mutex
	return &Transport{Inner: inner, Seed: r.Uint64(), Plans: func(i int) Plan {
		mu.Lock()
		defer mu.Unlock()
		p := Plan{Jitter: jitter}
		if i < n {
			p = RandomPlan(r, kinds[r.IntN(len(kinds))])
			p.Jitter = jitter
		}
		return p
	}}
}

func (t *Transport) Dial(ctx context.Context) (transport.Link, error) {
	l, err := t.Inner.Dial(ctx)
	if err != nil {
		return nil, err
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	var p Plan
	if t.Plans != nil {
		p = t.Plans(t.dials)
	}
	c := Wrap(l, p, NewRand(t.Seed+uint64(t.dials)))
	t.dials++
	t.links = append(t.links, c)
	return c, nil
}

func (t *Transport) Name() string { return "fault:" + t.Inner.Name() }

// Dials is how many links were opened.
func (t *Transport) Dials() int {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.dials
}

// Fired is how many links delivered their fault.
func (t *Transport) Fired() int {
	t.mu.Lock()
	defer t.mu.Unlock()
	n := 0
	for _, c := range t.links {
		c.mu.Lock()
		if c.fired {
			n++
		}
		c.mu.Unlock()
	}
	return n
}

// CutLast closes the newest link from outside, as a dead network would.
func (t *Transport) CutLast() {
	t.mu.Lock()
	defer t.mu.Unlock()
	if len(t.links) > 0 {
		_ = t.links[len(t.links)-1].Link.Close()
	}
}

// Counting counts the bytes through each direction of the links it dials.
type Counting struct {
	transport.Transport
	mu                    sync.Mutex
	ReadBytes, WroteBytes int
}

func (c *Counting) Dial(ctx context.Context) (transport.Link, error) {
	l, err := c.Transport.Dial(ctx)
	if err != nil {
		return nil, err
	}
	return &countLink{Link: l, c: c}, nil
}

type countLink struct {
	transport.Link
	c *Counting
}

func (l *countLink) Read(p []byte) (int, error) {
	n, err := l.Link.Read(p)
	l.c.mu.Lock()
	l.c.ReadBytes += n
	l.c.mu.Unlock()
	return n, err
}

func (l *countLink) Write(p []byte) (int, error) {
	n, err := l.Link.Write(p)
	l.c.mu.Lock()
	l.c.WroteBytes += n
	l.c.mu.Unlock()
	return n, err
}
