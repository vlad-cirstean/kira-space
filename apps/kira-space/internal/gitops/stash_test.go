package gitops_test

import (
	"reflect"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
)

func strPtr(s string) *string { return &s }

// TestStashPushArgs_LiteralPathspec is D14/F16/probe P22's own golden: every generated path is
// prefixed with `:(literal)` — the two-line hardening that closes a real over-match bug
// (`stash push -- 'x*.txt'` stashed `xy.txt` too) even though no caller in this repo populates
// paths today.
func TestStashPushArgs_LiteralPathspec(t *testing.T) {
	t.Parallel()
	got := gitops.StashPushArgs(nil, false, false, []string{"a*.txt", "b.txt"})
	want := []string{"stash", "push", "--", ":(literal)a*.txt", ":(literal)b.txt"}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("StashPushArgs(paths) = %v, want %v", got, want)
	}
}

func TestStashPushArgs_NoPathsNoTrailingDashDash(t *testing.T) {
	t.Parallel()
	got := gitops.StashPushArgs(nil, true, false, nil)
	want := []string{"stash", "push", "-u"}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("StashPushArgs(no paths) = %v, want %v", got, want)
	}
}

func TestStashPushArgs_MessageAndKeepIndex(t *testing.T) {
	t.Parallel()
	got := gitops.StashPushArgs(strPtr("my message"), false, true, nil)
	want := []string{"stash", "push", "-k", "-m", "my message"}
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("StashPushArgs = %v, want %v", got, want)
	}
}

// TestAutoStashMessage_NoNewline is D3's own guard: the message becomes a single reflog-subject
// line, so it must never contain one, and must carry the deliberate marker prefix (D1).
func TestAutoStashMessage_NoNewline(t *testing.T) {
	t.Parallel()
	got := gitops.AutoStashMessage("feature/topic")
	want := "auto-stash: switching to feature/topic"
	if got != want {
		t.Fatalf("AutoStashMessage = %q, want %q", got, want)
	}
	if strings.ContainsAny(got, "\n\r") {
		t.Fatalf("AutoStashMessage contains a newline: %q", got)
	}
	if !strings.HasPrefix(got, gitops.AutoStashMessagePrefix) {
		t.Fatalf("AutoStashMessage %q does not start with the marker prefix %q", got, gitops.AutoStashMessagePrefix)
	}
}
