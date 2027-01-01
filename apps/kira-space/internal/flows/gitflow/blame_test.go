package gitflow_test

import (
	"fmt"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
)

// Guards blame.line against git blame --line-porcelain across three authors.
func TestBlameLine(t *testing.T) {
	r := newRig(t)
	repo := r.app.NewRepo("proj")
	repo.Commit("alice writes", map[string]string{"f.txt": "l1\nl2\n"})
	repo.Write("f.txt", "l1\nl2\nl3\nl4\n")
	repo.Git("add", "-A")
	repo.Git("commit", "-q", "--author=Bob Builder <bob@example.com>", "-m", "bob adds")
	repo.Write("f.txt", "l1\nl2\nl3\nl4\nl5\nl6\n")
	repo.Git("add", "-A")
	repo.Git("commit", "-q", "--author=Carol Coder <carol@example.com>", "-m", "carol adds")
	id := r.open(repo.Dir).RepoID

	authors := map[string]bool{}
	for line := 1; line <= 6; line++ {
		got := wirestream.GitCall[porcelain.BlameLine](t, r.gs, "blame.line", gitrpc.BlameLineParams{RepoID: id, Path: "f.txt", Line: line})
		var wantSha, wantAuthor, wantSummary string
		for i, l := range lines(repo.Git("blame", "--line-porcelain", "-L", fmt.Sprintf("%d,%d", line, line), "f.txt")) {
			switch {
			case i == 0:
				wantSha = strings.Fields(l)[0]
			case strings.HasPrefix(l, "author "):
				wantAuthor = strings.TrimPrefix(l, "author ")
			case strings.HasPrefix(l, "summary "):
				wantSummary = strings.TrimPrefix(l, "summary ")
			}
		}
		if got.SHA != wantSha || got.Author != wantAuthor || got.Summary != wantSummary {
			t.Fatalf("line %d = %+v, git blame: %s %q %q", line, got, wantSha, wantAuthor, wantSummary)
		}
		if got.AuthorTimeSeconds <= 0 {
			t.Fatalf("line %d authorTimeSeconds = %d", line, got.AuthorTimeSeconds)
		}
		if line == 2 {
			r.app.Contract(t, "git-blame", "git:blame.line#line-2", got, flowtest.Mask("sha", "authorTimeSeconds"))
		}
		authors[got.Author] = true
	}
	if len(authors) != 3 {
		t.Fatalf("blame saw %d authors (%v), want 3", len(authors), authors)
	}
	if err := r.gs.Request("blame.line", gitrpc.BlameLineParams{RepoID: id, Path: "f.txt", Line: 99}, nil); err == nil {
		t.Fatal("blame.line past the end of the file succeeded, want an error")
	}
}

// Guards blame.line with a rev: reads the blob at that commit, even once the file is deleted.
func TestBlameLineAtRevision(t *testing.T) {
	r := newRig(t)
	repo := r.app.NewRepo("proj")
	repo.Commit("alice writes", map[string]string{"f.txt": "l1\nl2\n"})
	repo.Write("f.txt", "l1\nl2\nl3\nl4\n")
	repo.Git("add", "-A")
	repo.Git("commit", "-q", "--author=Bob Builder <bob@example.com>", "-m", "bob adds")
	rev := strings.TrimSpace(repo.Git("rev-parse", "HEAD"))
	repo.Write("f.txt", "l1\nl2\nl3\nl4\nl5\nl6\n")
	repo.Git("add", "-A")
	repo.Git("commit", "-q", "--author=Carol Coder <carol@example.com>", "-m", "carol adds")
	repo.Git("rm", "-q", "f.txt")
	repo.Git("commit", "-q", "-m", "remove f")
	id := r.open(repo.Dir).RepoID

	for line := 1; line <= 4; line++ {
		got := wirestream.GitCall[porcelain.BlameLine](t, r.gs, "blame.line", gitrpc.BlameLineParams{RepoID: id, Path: "f.txt", Line: line, Rev: rev})
		var wantSha, wantAuthor string
		for i, l := range lines(repo.Git("blame", "--line-porcelain", "-L", fmt.Sprintf("%d,%d", line, line), rev, "--", "f.txt")) {
			switch {
			case i == 0:
				wantSha = strings.Fields(l)[0]
			case strings.HasPrefix(l, "author "):
				wantAuthor = strings.TrimPrefix(l, "author ")
			}
		}
		if got.SHA != wantSha || got.Author != wantAuthor {
			t.Fatalf("line %d at rev = %+v, git blame: %s %q", line, got, wantSha, wantAuthor)
		}
		if line == 3 {
			r.app.Contract(t, "git-blame", "git:blame.line#rev-line-3", got, flowtest.Mask("sha", "authorTimeSeconds"))
		}
	}
	if err := r.gs.Request("blame.line", gitrpc.BlameLineParams{RepoID: id, Path: "f.txt", Line: 5, Rev: rev}, nil); err == nil {
		t.Fatal("blame.line past the end of the file at rev succeeded, want an error")
	}
	if we := wireErr(t, r.gs, "blame.line", gitrpc.BlameLineParams{RepoID: id, Path: "f.txt", Line: 1, Rev: "-x"}); we.Code != "E_CONTRACT" {
		t.Fatalf("rev -x error = %+v, want E_CONTRACT", we)
	}
}
