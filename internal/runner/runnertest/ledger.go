package runnertest

import (
	"bytes"
	"fmt"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// Entry is one record the desktop applied, decoded.
type Entry struct {
	Seq  uint64
	Kind journal.Kind
	Text string // output bytes, line text, or hook body
	Exit *proto.ExitPayload
	Gap  *journal.Gap
}

// Ledger is a client.Handler that keeps everything the desktop applied for one session, across
// reconnects. Scenarios assert on it: order, repeats, hooks, exit.
type Ledger struct {
	mu      sync.Mutex
	entries []Entry
}

// Apply implements client.Handler.
func (l *Ledger) Apply(r *proto.Record) error {
	e := Entry{Seq: r.Seq, Kind: journal.Kind(r.Kind)}
	switch e.Kind {
	case journal.KindOutput:
		e.Text = string(r.Payload)
	case journal.KindLine:
		var p proto.LinePayload
		if err := proto.Decode(r.Payload, &p); err != nil {
			return err
		}
		e.Text = string(p.Text)
	case journal.KindHook:
		var p proto.HookPayload
		if err := proto.Decode(r.Payload, &p); err != nil {
			return err
		}
		e.Text = string(p.Body)
	case journal.KindExit:
		var p proto.ExitPayload
		if err := proto.Decode(r.Payload, &p); err != nil {
			return err
		}
		e.Exit = &p
	case journal.KindGap:
		g, err := journal.DecodeGap(r.Payload)
		if err != nil {
			return err
		}
		e.Gap = &g
	}
	l.mu.Lock()
	l.entries = append(l.entries, e)
	l.mu.Unlock()
	return nil
}

// Entries is a copy of what was applied.
func (l *Ledger) Entries() []Entry {
	l.mu.Lock()
	defer l.mu.Unlock()
	return append([]Entry(nil), l.entries...)
}

// Count is how many records were applied.
func (l *Ledger) Count() int {
	l.mu.Lock()
	defer l.mu.Unlock()
	return len(l.entries)
}

// Texts is the text of every entry of kind, in applied order.
func (l *Ledger) Texts(kind journal.Kind) []string {
	var out []string
	for _, e := range l.Entries() {
		if e.Kind == kind {
			out = append(out, e.Text)
		}
	}
	return out
}

// Output is every output byte applied, concatenated.
func (l *Ledger) Output() string { return strings.Join(l.Texts(journal.KindOutput), "") }

// Exits is every exit record applied.
func (l *Ledger) Exits() []*proto.ExitPayload {
	var out []*proto.ExitPayload
	for _, e := range l.Entries() {
		if e.Exit != nil {
			out = append(out, e.Exit)
		}
	}
	return out
}

// Gaps is every gap record applied.
func (l *Ledger) Gaps() []journal.Gap {
	var out []journal.Gap
	for _, e := range l.Entries() {
		if e.Gap != nil {
			out = append(out, *e.Gap)
		}
	}
	return out
}

// Saw reports whether any applied text contains s.
func (l *Ledger) Saw(s string) bool {
	for _, e := range l.Entries() {
		if strings.Contains(e.Text, s) {
			return true
		}
	}
	return false
}

// Check returns why the ledger breaks the delivery contract, or "". Seqs must strictly increase
// (no repeat, no reorder); with dense they must also have no hole. At most one exit may be applied
// and it must be last.
func (l *Ledger) Check(dense bool) string {
	es := l.Entries()
	for i, e := range es {
		if i > 0 {
			prev := es[i-1].Seq
			switch {
			case e.Seq <= prev:
				return fmt.Sprintf("entry %d seq %d does not follow %d", i, e.Seq, prev)
			case dense && e.Seq != prev+1:
				return fmt.Sprintf("hole between seq %d and %d", prev, e.Seq)
			}
		}
		if e.Exit != nil && i != len(es)-1 {
			return fmt.Sprintf("exit at seq %d is not last: seq %d kind %d follows", e.Seq, es[i+1].Seq, es[i+1].Kind)
		}
	}
	if dense && len(es) > 0 && es[0].Seq != 1 {
		return fmt.Sprintf("first seq %d, want 1", es[0].Seq)
	}
	return ""
}

// HooksDelivered returns why the hooks answered 200 (want, in post order) are not exactly the
// hooks applied, once each and in order, or "".
func (l *Ledger) HooksDelivered(want []string) string {
	got := l.Texts(journal.KindHook)
	if len(got) != len(want) {
		return fmt.Sprintf("%d hooks applied, %d acknowledged", len(got), len(want))
	}
	for i := range want {
		if !bytes.Equal([]byte(got[i]), []byte(want[i])) {
			return fmt.Sprintf("hook %d is %q, want %q", i, got[i], want[i])
		}
	}
	return ""
}
