package gitsession

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// TestSubtractOwnWorktree_NFDWorktreePathMatchesNFCOwnRoot is the regression guard.
// subtractOwnWorktree itself is unchanged by this phase — the fix is (Identify composes Root)
// plus (ParseRefRows composes %(worktreepath)) making both sides of this comparison NFC by the time
// they reach here, not a new normalization call inside this function. Byte literals only: no
// filesystem involved, so the case holds regardless of what this container's own filesystem does
// with the two forms.
func TestSubtractOwnWorktree_NFDWorktreePathMatchesNFCOwnRoot(t *testing.T) {
	t.Parallel()
	composedE := string([]byte{0xc3, 0xa9})         // U+00E9, composed "é"
	decomposedE := string([]byte{0x65, 0xcc, 0x81}) // "e" + U+0301, decomposed "é"

	// A hand-built NUL-framed for-each-ref record (RefsFormat's own eleven \x00-delimited fields,
	// F3) whose %(worktreepath) is spelled NFD — exactly as git's own worktree registry could
	// report it before core.precomposeunicode=true, or on a pre-G27 client's persisted state.
	record := "refs/heads/main\x00" + strings.Repeat("a", 40) + "\x00commit\x00\x00\x000\x00*\x00\x00" +
		"/repo/caf" + decomposedE + "\x00\x00\x00\n"
	rows, err := porcelain.ParseRefRows([]byte(record), false)
	if err != nil {
		t.Fatalf("ParseRefRows: %v", err)
	}
	if len(rows) != 1 {
		t.Fatalf("got %d rows, want 1", len(rows))
	}

	// ownRoot as Identify (D5a) would hand it back: composed.
	ownRoot := "/repo/caf" + composedE

	out := subtractOwnWorktree(rows, ownRoot)
	if len(out) != 1 {
		t.Fatalf("got %d rows, want 1", len(out))
	}
	if out[0].CheckedOutIn != nil {
		t.Errorf("CheckedOutIn = %q, want nil (own worktree, two spellings of one directory)", *out[0].CheckedOutIn)
	}
}

// TestSubtractOwnWorktree_DifferentWorktreeIsKept is the negative twin: a genuinely different
// worktree's CheckedOutIn must survive even once both sides are NFC.
func TestSubtractOwnWorktree_DifferentWorktreeIsKept(t *testing.T) {
	t.Parallel()
	composedE := string([]byte{0xc3, 0xa9})
	ownRoot := "/repo/caf" + composedE
	elsewhere := "/repo-wt/caf" + composedE

	rows := []porcelain.RefRow{{Refname: "refs/heads/feature", CheckedOutIn: &elsewhere}}
	out := subtractOwnWorktree(rows, ownRoot)

	if len(out) != 1 || out[0].CheckedOutIn == nil || *out[0].CheckedOutIn != elsewhere {
		t.Fatalf("out = %+v, want CheckedOutIn preserved as %q", out, elsewhere)
	}
}
