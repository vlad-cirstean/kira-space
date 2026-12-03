package gitops_test

import (
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
)

func TestRebaseArgs_RebaseMerges(t *testing.T) {
	t.Parallel()
	if got, want := gitops.RebaseArgs("refs/remotes/origin/main", true),
		[]string{"rebase", "--rebase-merges", "refs/remotes/origin/main"}; !reflect.DeepEqual(got, want) {
		t.Fatalf("RebaseArgs(_, true) = %v, want %v", got, want)
	}
}

func TestRebaseArgs_PlainRebaseUnchanged(t *testing.T) {
	t.Parallel()
	if got, want := gitops.RebaseArgs("refs/remotes/origin/main", false),
		[]string{"rebase", "refs/remotes/origin/main"}; !reflect.DeepEqual(got, want) {
		t.Fatalf("RebaseArgs(_, false) = %v, want %v", got, want)
	}
}
