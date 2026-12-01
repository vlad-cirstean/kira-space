package agentapi

import "testing"

func TestTailLinesKeepsWholeLines(t *testing.T) {
	got, cut := TailLines("one\ntwo\nthree\n", 10)
	if !cut || got != "two\nthree\n" {
		t.Fatalf("TailLines = %q, %v, want the last whole lines", got, cut)
	}
	if got, cut := TailLines("one\ntwo\n", 8); cut || got != "one\ntwo\n" {
		t.Fatalf("TailLines at the cap = %q, %v, want it whole", got, cut)
	}
	if got, cut := TailLines("one\ntwo\nthree\n", 9); !cut || got != "three\n" {
		t.Fatalf("TailLines mid line = %q, %v", got, cut)
	}
}
