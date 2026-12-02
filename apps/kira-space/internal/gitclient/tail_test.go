package gitclient

import (
	"strings"
	"testing"
)

// tailWriter keeps the last max bytes across chunk sizes below, at and above the cap and over its compaction point.
func TestTailWriter(t *testing.T) {
	const max = 8
	stream := "0123456789abcdefghijklmnopqrstuvwxyz"
	for _, chunk := range []int{1, 3, 8, 9, 20, len(stream)} {
		w := &tailWriter{max: max}
		for rest := stream; rest != ""; {
			n := min(chunk, len(rest))
			if _, err := w.Write([]byte(rest[:n])); err != nil {
				t.Fatal(err)
			}
			rest = rest[n:]
		}
		got, cut := w.bytes()
		if string(got) != stream[len(stream)-max:] || !cut {
			t.Fatalf("chunk %d: tail %q cut %v, want %q cut", chunk, got, cut, stream[len(stream)-max:])
		}
	}
	w := &tailWriter{max: max}
	_, _ = w.Write([]byte(strings.Repeat("x", max)))
	if got, cut := w.bytes(); len(got) != max || cut {
		t.Fatalf("exactly max bytes: %q cut %v, want all and no cut", got, cut)
	}
}
