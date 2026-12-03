package porcelain_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

func TestParseLeftRightCount(t *testing.T) {
	t.Parallel()
	left, right, err := porcelain.ParseLeftRightCount([]byte("3\t5\n"))
	if err != nil {
		t.Fatalf("ParseLeftRightCount: %v", err)
	}
	if left != 3 || right != 5 {
		t.Fatalf("left=%d right=%d, want 3,5", left, right)
	}
}

func TestParseLeftRightCount_Zero(t *testing.T) {
	t.Parallel()
	left, right, err := porcelain.ParseLeftRightCount([]byte("0\t0"))
	if err != nil {
		t.Fatalf("ParseLeftRightCount: %v", err)
	}
	if left != 0 || right != 0 {
		t.Fatalf("left=%d right=%d, want 0,0", left, right)
	}
}

func TestParseLeftRightCount_Garbage(t *testing.T) {
	t.Parallel()
	if _, _, err := porcelain.ParseLeftRightCount([]byte("not a count")); err == nil {
		t.Fatal("want an error over garbage input")
	}
	if _, _, err := porcelain.ParseLeftRightCount([]byte("3")); err == nil {
		t.Fatal("want an error over a single-field line")
	}
	if _, _, err := porcelain.ParseLeftRightCount([]byte("x\ty")); err == nil {
		t.Fatal("want an error over non-numeric fields")
	}
}
