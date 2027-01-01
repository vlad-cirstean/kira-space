package adeflow_test

import (
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
)

func TestQueueLinkCycles(t *testing.T) {
	f := newBaseFx(t)
	_, base := f.task(t, "Base", adewire.BaseChoice{})
	_, a := f.task(t, "A", adewire.BaseChoice{BranchID: base.ID})
	_, b := f.task(t, "B", adewire.BaseChoice{})
	queue := func(branch, after string) error {
		return f.app.W.AdeTask.SetQueuedAfter(ctx, adewire.SetQueuedAfterArgs{BranchID: branch, AfterBranchID: after})
	}

	// A has a base branch and a queue link; the reverse link closes a cycle through either edge.
	if err := queue(a.ID, b.ID); err != nil {
		t.Fatal(err)
	}
	if err := queue(b.ID, a.ID); err == nil {
		t.Fatal("queuing B after A, which is queued after B, was accepted")
	}
	if err := queue(base.ID, a.ID); err == nil {
		t.Fatal("queuing the base after its stacked branch was accepted")
	}
	if err := queue(a.ID, ""); err != nil {
		t.Fatal(err)
	}

	// Opposite links sent together: exactly one lands.
	for round := range 20 {
		var wg sync.WaitGroup
		errs := make([]error, 2)
		for i, pair := range [][2]string{{a.ID, b.ID}, {b.ID, a.ID}} {
			wg.Add(1)
			go func() {
				defer wg.Done()
				errs[i] = queue(pair[0], pair[1])
			}()
		}
		wg.Wait()
		if (errs[0] == nil) == (errs[1] == nil) {
			t.Fatalf("round %d: opposite queue links = %v and %v, want exactly one accepted", round, errs[0], errs[1])
		}
		for _, id := range []string{a.ID, b.ID} {
			if err := queue(id, ""); err != nil {
				t.Fatal(err)
			}
		}
	}
}

// Base writes share the queue links' cycle check: two drafts of different tasks, each set on the
// other at once, never both land.
func TestBaseLinkCycles(t *testing.T) {
	f := newBaseFx(t)
	_, a := f.task(t, "A", adewire.BaseChoice{})
	_, b := f.task(t, "B", adewire.BaseChoice{})
	setBase := func(branch, onto string) error {
		return f.app.W.AdeTask.SetBranchBase(ctx, adewire.SetBranchBaseArgs{BranchID: branch, Base: adewire.BaseChoice{BranchID: onto}})
	}
	for round := range 20 {
		var wg sync.WaitGroup
		errs := make([]error, 2)
		for i, pair := range [][2]string{{a.ID, b.ID}, {b.ID, a.ID}} {
			wg.Add(1)
			go func() {
				defer wg.Done()
				errs[i] = setBase(pair[0], pair[1])
			}()
		}
		wg.Wait()
		if (errs[0] == nil) == (errs[1] == nil) {
			t.Fatalf("round %d: opposite bases = %v and %v, want exactly one accepted", round, errs[0], errs[1])
		}
		for _, id := range []string{a.ID, b.ID} {
			if err := f.app.W.AdeTask.SetBranchBase(ctx, adewire.SetBranchBaseArgs{BranchID: id}); err != nil {
				t.Fatal(err)
			}
		}
	}
}
