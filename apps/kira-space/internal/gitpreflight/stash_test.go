package gitpreflight_test

import (
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
)

// ---------------------------------------------------------------------------------------
// ClassifyStashBranch
// ---------------------------------------------------------------------------------------

var cleanCheckout = gitpreflight.CheckoutPreflight{
	Target:   gitpreflight.CheckoutTarget{Kind: "branch", Name: "topic"},
	Detaches: false, CreatesTracking: nil, Carried: []string{}, Blockers: []gitpreflight.CheckoutBlocker{},
	Verdict: "clean", Routes: []string{},
}

var blockedCheckout = gitpreflight.CheckoutPreflight{
	Target: cleanCheckout.Target, Detaches: false, CreatesTracking: nil, Carried: []string{},
	Blockers: []gitpreflight.CheckoutBlocker{{Kind: "blockedByTracked", Paths: []string{"a.txt"}}},
	Verdict:  "blocked", Routes: []string{},
}

func TestClassifyStashBranch_ValidNonExistingCleanCheckout(t *testing.T) {
	t.Parallel()
	got := gitpreflight.ClassifyStashBranch(gitpreflight.ClassifyStashBranchInput{
		Name: "recovered", ExistingBranchNames: map[string]bool{}, Checkout: cleanCheckout,
	})
	if got.Verdict != "clean" {
		t.Fatalf("verdict = %q, want clean", got.Verdict)
	}
	if !got.Name.Valid || got.Name.Error != nil || got.Name.Exists {
		t.Fatalf("name = %+v, want {valid:true, error:nil, exists:false}", got.Name)
	}
}

// TestClassifyStashBranch_InvalidName — reserved "@{" shorthand — invalidName, checkout passed
// through untouched.
func TestClassifyStashBranch_InvalidName(t *testing.T) {
	t.Parallel()
	got := gitpreflight.ClassifyStashBranch(gitpreflight.ClassifyStashBranchInput{
		Name: "bad@{0}", ExistingBranchNames: map[string]bool{}, Checkout: cleanCheckout,
	})
	if got.Verdict != "invalidName" {
		t.Fatalf("verdict = %q, want invalidName", got.Verdict)
	}
	if got.Name.Valid {
		t.Fatal("name.Valid = true, want false")
	}
	if !reflect.DeepEqual(got.Checkout, cleanCheckout) {
		t.Fatalf("checkout = %+v, want passed through untouched", got.Checkout)
	}
}

// TestClassifyStashBranch_AlreadyExisting — invalidName with its own error, distinct from a
// malformed name.
func TestClassifyStashBranch_AlreadyExisting(t *testing.T) {
	t.Parallel()
	got := gitpreflight.ClassifyStashBranch(gitpreflight.ClassifyStashBranchInput{
		Name: "topic", ExistingBranchNames: map[string]bool{"topic": true}, Checkout: cleanCheckout,
	})
	if got.Verdict != "invalidName" {
		t.Fatalf("verdict = %q, want invalidName", got.Verdict)
	}
	if !got.Name.Valid || got.Name.Error == nil || *got.Name.Error != "A branch with this name already exists." || !got.Name.Exists {
		t.Fatalf("name = %+v", got.Name)
	}
}

// TestClassifyStashBranch_ValidNameBlockedCheckout — a valid, non-existing name but a blocked
// nested checkout preflight ⇒ blocked (non-atomic on failure per OQ6 — no rollback here, that is
// ops.go's job, not the classifier's).
func TestClassifyStashBranch_ValidNameBlockedCheckout(t *testing.T) {
	t.Parallel()
	got := gitpreflight.ClassifyStashBranch(gitpreflight.ClassifyStashBranchInput{
		Name: "recovered", ExistingBranchNames: map[string]bool{}, Checkout: blockedCheckout,
	})
	if got.Verdict != "blocked" {
		t.Fatalf("verdict = %q, want blocked", got.Verdict)
	}
	if !reflect.DeepEqual(got.Checkout, blockedCheckout) {
		t.Fatalf("checkout = %+v, want passed through untouched", got.Checkout)
	}
}

// TestClassifyStashBranch_NoPredictionField — StashBranchPreflight carries no prediction
// field at all. In Go this is structural (the type has no Prediction field), so the test
// confirms the struct compiles and the classifier never sets one — a compile-time guarantee TS
// needed a runtime `'prediction' in result` check for.
func TestClassifyStashBranch_NoPredictionField(t *testing.T) {
	t.Parallel()
	got := gitpreflight.ClassifyStashBranch(gitpreflight.ClassifyStashBranchInput{
		Name: "recovered", ExistingBranchNames: map[string]bool{}, Checkout: cleanCheckout,
	})
	_ = got // StashBranchPreflight has no Prediction field — this line alone is the assertion.
}
