package shell_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/internal/shell"
)

// Count() is the seam AttachCloseFlush reads (closeflush.go) to decide Hide() vs Close() for a window finishing its close-flush
// wait: `== 1` means "I am the only window left, closing me for real would orphan my webview process with nothing able to bring
// it back but a brand-new one". These tests exercise Count() against Add/RemoveAndCount, the registry entry points main.go's
// openWindow uses, not the AttachCloseFlush decision itself: RegisterHook's dispatch calls into Wails' InvokeSync main-thread
// pump the moment any hook lets a real Close()/Hide() through (window_test.go's newAttachedWindow comment: unsafe outside a
// real app.Run() loop). A nil *application.WebviewWindow is fine here: Add, Count and RemoveAndCount never call a method on the
// window; RemoveAndCount only invokes its detach closure.
func TestWindowRegistry_Count(t *testing.T) {
	r := shell.NewWindowRegistry()

	if got := r.Count(); got != 0 {
		t.Fatalf("Count() on an empty registry = %d, want 0", got)
	}

	r.Add("main", 0, nil, func() {})
	if got := r.Count(); got != 1 {
		t.Fatalf("Count() after adding one window = %d, want 1 (the case AttachCloseFlush's isLastWindow must see as true)", got)
	}

	r.Add("second", 1, nil, func() {})
	if got := r.Count(); got != 2 {
		t.Fatalf("Count() after adding a second window = %d, want 2 (isLastWindow must see this as false for either key)", got)
	}

	// Closing a non-last window: RemoveAndCount's own return value (used by main.go's D5
	// row-deletion decision) and Count() must agree — both read the same registry.
	if remaining := r.RemoveAndCount("second"); remaining != 1 {
		t.Fatalf("RemoveAndCount(\"second\") = %d, want 1 remaining", remaining)
	}
	if got := r.Count(); got != 1 {
		t.Fatalf("Count() after removing the second window = %d, want 1", got)
	}

	// The last window closing for real (the quit path, or a Close() that already ran) empties
	// the registry — the state in which main.go's own AttachReopen is the only thing left that
	// can bring a window back, by minting a genuinely new one.
	if remaining := r.RemoveAndCount("main"); remaining != 0 {
		t.Fatalf("RemoveAndCount(\"main\") = %d, want 0 remaining", remaining)
	}
	if got := r.Count(); got != 0 {
		t.Fatalf("Count() after removing the last window = %d, want 0", got)
	}
}

// A key that was never registered (a duplicate/late WindowClosing dispatch — RemoveAndCount's
// own doc comment names this exact case) must not change Count() at all.
func TestWindowRegistry_Count_UnaffectedByRemovingAnUnknownKey(t *testing.T) {
	r := shell.NewWindowRegistry()
	r.Add("main", 0, nil, func() {})

	if remaining := r.RemoveAndCount("never-added"); remaining != 1 {
		t.Fatalf("RemoveAndCount of an unknown key = %d, want 1 (unchanged)", remaining)
	}
	if got := r.Count(); got != 1 {
		t.Fatalf("Count() after removing an unknown key = %d, want 1 (unchanged)", got)
	}
}

func TestWindowRegistry_MainKey(t *testing.T) {
	r := shell.NewWindowRegistry()
	if _, ok := r.MainKey(); ok {
		t.Fatal("MainKey on an empty registry reported a window")
	}
	r.AddEphemeral("a-review", nil, func() {})
	r.Add("z", 0, nil, func() {})
	r.Add("a", 1, nil, func() {})
	if k, _ := r.MainKey(); k != "z" {
		t.Fatalf("MainKey = %q, want the lowest order z, not the smallest key", k)
	}
	r.Add("b", 0, nil, func() {})
	if k, _ := r.MainKey(); k != "b" {
		t.Fatalf("MainKey = %q, want b (order tie, smaller key)", k)
	}
}
