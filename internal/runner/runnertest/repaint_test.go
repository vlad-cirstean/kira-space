package runnertest

import (
	"fmt"
	"math/rand/v2"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// repaintHandler keeps what a reopened session applied apart from what it only repainted. Like the
// desktop's backend it paints output and lines, never a hook or exit.
type repaintHandler struct{ applied, painted Ledger }

func (h *repaintHandler) Apply(r *proto.Record) error { return h.applied.Apply(r) }
func (h *repaintHandler) Repaint(r *proto.Record) error {
	if k := journal.Kind(r.Kind); k != journal.KindOutput && k != journal.KindLine {
		return nil
	}
	return h.painted.Apply(r)
}

// A desktop that restarts reopens its session with OpenRepaint: every record it applied before
// goes to Repaint in order, never to Apply; hooks reach neither, so each stays delivered once;
// what comes after goes to Apply once, dense from the old cursor. A link cut during the replay
// does not repeat or lose an applied record.
func TestRepaintReopen(t *testing.T) {
	Leaks(t)
	for _, mode := range []string{proto.ModePipe, proto.ModePTY} {
		t.Run(mode, func(t *testing.T) {
			Some(t, 3, func(t *testing.T, r *rand.Rand) {
				state := t.TempDir()
				srv := InProcess(t, state, nil)
				hold := filepath.Join(t.TempDir(), "release")
				script := fmt.Sprintf(`echo a1; echo a2; while [ ! -e %q ]; do sleep 0.01; done; echo a3`, hold)
				spec := PipeSpec("s1", script)
				if mode == proto.ModePTY {
					spec = proto.SpawnSpec{Session: "s1", Mode: proto.ModePTY, Argv: []string{"sh", "-c", script}, Cols: 80, Rows: 24}
				}
				store := &MemStore{}
				a := NewClient(t, Unix(state), store, nil)
				if _, err := a.Start(t.Context(), spec); err != nil {
					t.Fatal(err)
				}
				before := &Ledger{}
				sa, err := a.Open("s1", before)
				if err != nil {
					t.Fatal(err)
				}
				WaitFor(t, 10*time.Second, "output before the restart", func() bool { return before.Saw("a2") })
				hooks := NewHooks(srv.HooksSockPath(), srv.HookToken)
				t.Cleanup(hooks.Close)
				if err := hooks.Post("s1", HookBody("s1", 0)); err != nil {
					t.Fatal(err)
				}
				WaitFor(t, 10*time.Second, "hook applied", func() bool { return len(before.Texts(journal.KindHook)) == 1 })
				last := sa.Last()
				sa.Close() // the old desktop quits; the session keeps running

				faulty := Faulty(Unix(state), r, 1, 0, KindCut, KindTruncate)
				b := NewClient(t, faulty, store, nil)
				h := &repaintHandler{}
				sb, err := b.OpenRepaint("s1", h)
				if err != nil {
					t.Fatal(err)
				}
				if err := os.WriteFile(hold, nil, 0o600); err != nil {
					t.Fatal(err)
				}
				select {
				case <-sb.Done():
				case <-time.After(30 * time.Second):
					t.Fatalf("session never ended: applied %d records", h.applied.Count())
				}
				if sb.Err() != nil {
					t.Fatalf("session error: %v", sb.Err())
				}

				painted := h.painted.Entries()
				for i, e := range painted {
					if e.Seq > last {
						t.Fatalf("repainted seq %d is above the old cursor %d", e.Seq, last)
					}
					if e.Kind == journal.KindHook || e.Exit != nil {
						t.Fatalf("repainted a %d record at seq %d", e.Kind, e.Seq)
					}
					if i > 0 && e.Seq <= painted[i-1].Seq {
						t.Fatalf("repaint out of order: seq %d after %d", e.Seq, painted[i-1].Seq)
					}
				}
				if faulty.Fired() == 0 { // a clean replay holds all of what the old desktop saw
					if got := h.painted.Output() + strings.Join(h.painted.Texts(journal.KindLine), "\n"); !strings.Contains(got, "a1") || !strings.Contains(got, "a2") {
						t.Fatalf("repainted %q, want a1 and a2", got)
					}
				}

				applied := h.applied.Entries()
				if len(applied) == 0 || applied[0].Seq != last+1 {
					t.Fatalf("applied starts at %+v, want seq %d", applied, last+1)
				}
				for i, e := range applied {
					if i > 0 && e.Seq != applied[i-1].Seq+1 {
						t.Fatalf("applied hole or repeat: seq %d after %d", e.Seq, applied[i-1].Seq)
					}
					if e.Kind == journal.KindHook {
						t.Fatalf("hook seq %d applied again", e.Seq)
					}
				}
				if why := h.applied.Check(false); why != "" {
					t.Fatal(why)
				}
				if got := h.applied.Output() + strings.Join(h.applied.Texts(journal.KindLine), "\n"); !strings.Contains(got, "a3") || strings.Contains(got, "a1") {
					t.Fatalf("applied %q, want a3 only", got)
				}
				if ex := h.applied.Exits(); len(ex) != 1 || ex[0].Code != 0 {
					t.Fatalf("exits %+v, want one clean exit", ex)
				}
			})
		})
	}
}
