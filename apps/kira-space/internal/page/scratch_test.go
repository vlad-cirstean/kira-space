package page

import (
	"bytes"
	"testing"
)


func TestTruncateUTF8ToBoundary_LatinOneStyleRunIsNotTreatedAsContinuationBytes(t *testing.T) {
	b := bytes.Repeat([]byte{0xE9}, 20) // 0xE9 = 'é' in Latin-1; a valid 3-byte UTF-8 lead byte's
	// own first byte, but never followed by real continuation bytes here.
	got := truncateUTF8ToBoundary(b, 10)
	if len(got) != 10 {
		t.Fatalf("len(got) = %d, want exactly 10 (no back-off past a non-continuation byte)", len(got))
	}
}

// A genuine multi-byte UTF-8 rune split by the cut must still be dropped entirely, matching
// page.ts's own boundary rule (and Go's pre-fix behavior for this exact, valid-UTF-8 case).
func TestTruncateUTF8ToBoundary_DropsAGenuinelySplitMultiByteRune(t *testing.T) {
	s := "ab€" // 'a', 'b', then '€' (E2 82 AC, a 3-byte rune) — 5 bytes total.
	b := []byte(s)
	if len(b) != 5 {
		t.Fatalf("setup: len(b) = %d, want 5", len(b))
	}
	got := truncateUTF8ToBoundary(b, 4) // cuts one byte into the 3-byte rune (E2 82, missing AC).
	if string(got) != "ab" {
		t.Errorf("got %q, want %q (the incomplete rune dropped entirely)", got, "ab")
	}
}

func TestTruncateUTF8ToBoundary_BackOffNeverExceedsThreeBytes(t *testing.T) {
	b := bytes.Repeat([]byte{0x80}, 20) // every byte matches the continuation-byte bit pattern.
	got := truncateUTF8ToBoundary(b, 10)
	if len(got) != 7 {
		t.Errorf("len(got) = %d, want exactly 7 (at most 3 bytes backed off from the 10-byte cut)", len(got))
	}
}

func TestTruncateUTF8ToBoundary_NoTruncationNeeded(t *testing.T) {
	b := []byte("hello")
	got := truncateUTF8ToBoundary(b, 10)
	if string(got) != "hello" {
		t.Errorf("got %q, want the input unchanged", got)
	}
}
