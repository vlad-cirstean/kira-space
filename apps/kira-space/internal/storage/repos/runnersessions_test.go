package repos_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

func TestRunnerSessionsSeqNeverMovesBack(t *testing.T) {
	r := &repos.RunnerSessionsRepo{DB: newCoreRepos(t).DB}
	s := repos.RunnerSession{SessionID: "s1", HostID: "local", RunnerVer: "0.3.32", Kind: "pty", Owner: "t1"}
	if err := r.Put(s); err != nil {
		t.Fatal(err)
	}
	for _, seq := range []uint64{5, 3, 9} {
		if err := r.SetLastSeq("s1", seq); err != nil {
			t.Fatal(err)
		}
	}
	if err := r.Put(s); err != nil { // retried registration keeps the seq
		t.Fatal(err)
	}
	if got, err := r.LastSeq("s1"); err != nil || got != 9 {
		t.Fatalf("LastSeq = %d, %v; want 9", got, err)
	}
	if got, _ := r.LastSeq("missing"); got != 0 {
		t.Fatalf("unknown session LastSeq = %d, want 0", got)
	}
	rows, err := r.ListByHost("local")
	if err != nil || len(rows) != 1 || rows[0].LastSeq != 9 {
		t.Fatalf("ListByHost = %+v, %v", rows, err)
	}
	if err := r.Delete("s1"); err != nil {
		t.Fatal(err)
	}
	if rows, _ := r.ListByHost("local"); len(rows) != 0 {
		t.Fatalf("after Delete: %+v", rows)
	}
}
