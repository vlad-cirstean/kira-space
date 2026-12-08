package runnertest

import (
	"math/rand/v2"
	"sync"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// Injector is a client.Config.Intercept that duplicates records and reorders them inside a window.
// The client trusts its link's order, so a reordered record that lands below the applied seq is
// dropped: scenarios assert a strictly increasing, repeat-free handler view, not completeness.
// Held records are released in a shuffled batch when the window fills and before the stream's
// Detached.
type Injector struct {
	Window  int     // reorder window; 0 or 1 disables reordering
	DupProb float64 // chance a record is delivered twice

	mu   sync.Mutex
	r    *rand.Rand
	held map[string][]*proto.Record
}

// NewInjector draws from r.
func NewInjector(r *rand.Rand, window int, dup float64) *Injector {
	return &Injector{r: r, Window: window, DupProb: dup, held: map[string][]*proto.Record{}}
}

// Intercept is the client.Config.Intercept function.
func (i *Injector) Intercept(m proto.Message) []proto.Message {
	i.mu.Lock()
	defer i.mu.Unlock()
	var out []proto.Message
	emit := func(r *proto.Record) {
		out = append(out, r)
		if i.r.Float64() < i.DupProb {
			out = append(out, r)
		}
	}
	release := func(session string) {
		h := i.held[session]
		delete(i.held, session)
		i.r.Shuffle(len(h), func(a, b int) { h[a], h[b] = h[b], h[a] })
		for _, r := range h {
			emit(r)
		}
	}
	switch m := m.(type) {
	case *proto.Record:
		if i.Window <= 1 {
			emit(m)
			return out
		}
		i.held[m.Session] = append(i.held[m.Session], m)
		if len(i.held[m.Session]) >= i.Window {
			release(m.Session)
		}
	case *proto.Detached:
		release(m.Session)
		out = append(out, m)
	default:
		out = append(out, m)
	}
	return out
}
