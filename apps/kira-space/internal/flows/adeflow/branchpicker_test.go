package adeflow_test

import (
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
)

// Contract branch-picker: tests/ui/ade-v2-branch-picker.spec.ts reads these.
const branchPicker = "branch-picker"

func candidatesOf(t *testing.T, app *wireapp.App, codeRepoID string) []adewire.CandidateBranch {
	t.Helper()
	res, err := app.W.AdeTask.CandidateBranches(ctx, adewire.CandidateBranchesArgs{CodeRepoID: codeRepoID})
	if err != nil {
		t.Fatalf("CandidateBranches(%q): %v", codeRepoID, err)
	}
	return res.Branches
}

func candidateNamed(list []adewire.CandidateBranch, name string) (adewire.CandidateBranch, bool) {
	for _, c := range list {
		if c.Name == name {
			return c, true
		}
	}
	return adewire.CandidateBranch{}, false
}

// Same scenario as tests/ui/ade-v2-branch-picker.spec.ts, asserted on the listing.
func TestBranchPicker(t *testing.T) {
	app := wireapp.New(t)
	repoA, bareA := app.CloneWithMain(filepath.Join(app.Work, "a"))
	repoB, _ := app.CloneWithMain(filepath.Join(app.Work, "b"))
	repoA.Git("config", "user.email", "author@example.com")
	a, b := app.ImportRepo(t, repoA.Dir), app.ImportRepo(t, repoB.Dir)

	repoA.Git("checkout", "-q", "-b", "feat/tracked", "main")
	repoA.Commit("Fix invoice totals", map[string]string{"tracked.txt": "t\n"})
	repoA.Git("push", "-q", "-u", "origin", "feat/tracked")
	repoA.Git("checkout", "-q", "-b", "feat/theirs", "main")
	repoA.Write("theirs.txt", "x\n")
	repoA.Git("add", "-A")
	repoA.Git("commit", "-q", "--author=Sara <sara@example.com>", "-m", "Their change")
	bareA.Git("branch", "feat/remote", "main")
	repoA.Git("fetch", "-q")
	repoA.Git("checkout", "-q", "-b", "feat/current", "main")
	repoA.Commit("Current work", map[string]string{"current.txt": "c\n"})
	gitOut(t, repoB.Dir, "branch", "feat/b-one")

	all := candidatesOf(t, app, "")
	for _, want := range []struct {
		name                      string
		repo                      string
		upstream, subject         string
		current, remoteOnly, mine bool
	}{
		{"feat/current", a.ID, "", "Current work", true, false, true},
		{"feat/tracked", a.ID, "origin/feat/tracked", "Fix invoice totals", false, false, true},
		{"feat/theirs", a.ID, "", "Their change", false, false, false},
		{"feat/remote", a.ID, "", "base", false, true, true},
		{"feat/b-one", b.ID, "", "base", false, false, true},
	} {
		got, ok := candidateNamed(all, want.name)
		if !ok {
			t.Fatalf("%s missing from %+v", want.name, all)
		}
		if got.CodeRepoID != want.repo || got.Upstream != want.upstream || got.Subject != want.subject ||
			got.Current != want.current || got.RemoteOnly != want.remoteOnly || got.Mine != want.mine {
			t.Errorf("%s = %+v, want %+v", want.name, got, want)
		}
	}
	if _, ok := candidateNamed(all, "main"); ok {
		t.Error("main listed as a candidate")
	}
	if len(all) != 5 {
		t.Errorf("candidates = %d, want 5: %+v", len(all), all)
	}
	app.Contract(t, branchPicker, "AdeTaskService.CandidateBranches#all", adewire.CandidateBranchesResult{Branches: all},
		flowtest.Mask("lastCommitAt", "codeRepoId"))

	args := adewire.AddExistingBranchArgs{CodeRepoID: a.ID, Name: "feat/tracked", TaskID: ""}
	app.Contract(t, branchPicker, "args:AdeTaskService.AddExistingBranch#picked", args, flowtest.Mask("codeRepoId"))
	if _, err := app.W.AdeTask.AddExistingBranch(ctx, args); err != nil {
		t.Fatalf("AddExistingBranch: %v", err)
	}
	if _, ok := candidateNamed(candidatesOf(t, app, ""), "feat/tracked"); ok {
		t.Error("picked branch still listed")
	}

	// A branch created after the listing is kept shows up once refs change.
	gitOut(t, repoB.Dir, "branch", "feat/late")
	deadline := time.Now().Add(waitFor)
	for {
		if _, ok := candidateNamed(candidatesOf(t, app, b.ID), "feat/late"); ok {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("feat/late never listed")
		}
		time.Sleep(50 * time.Millisecond)
	}
}

func TestReadLinkText(t *testing.T) {
	f := newHostLinkFixture(t, false)
	app := f.app
	read := func(text string) adewire.LinkReading {
		t.Helper()
		got, err := app.W.AdeTask.ReadLinkText(ctx, adewire.LinkTextArgs{Text: text})
		if err != nil {
			t.Fatalf("ReadLinkText(%q): %v", text, err)
		}
		return got
	}
	for _, c := range []struct{ text, kind string }{
		{issueURL, "issue"},
		{"acme/api#7", "issue"},
		{"http://www.github.com/acme/api/pull/11", "changeRequest"},
		{"https://github.com/acme/api/tree/feat/login", "branch"},
		{"ABC-12", "jira"},
		{"invoice", ""},
	} {
		if got := read(c.text); got.Kind != c.kind {
			t.Errorf("ReadLinkText(%q) = %+v, want kind %q", c.text, got, c.kind)
		}
	}
	if got := read(issueURL); got.Label != "Issue #7 acme/api" {
		t.Errorf("issue label = %q", got.Label)
	}
	app.Contract(t, branchPicker, "AdeTaskService.ReadLinkText#issue", read(issueURL))
	app.Contract(t, branchPicker, "AdeTaskService.ReadLinkText#changeRequest", read("http://www.github.com/acme/api/pull/11"))
	app.Contract(t, branchPicker, "AdeTaskService.ReadLinkText#plain", read("invoice"))

	args := adewire.CreateTaskArgs{
		Title: "", LinkText: issueURL, Notes: "", CodeRepoIDs: []string{}, Bases: map[string]adewire.BaseChoice{},
		Day: str("2026-09-22"),
	}
	app.Contract(t, branchPicker, "args:AdeTaskService.CreateTask#fromBranchSearch", args)
	created, err := app.W.AdeTask.CreateTask(ctx, args)
	if err != nil {
		t.Fatalf("CreateTask = %v", err)
	}
	wantLinked(t, "intake row", taskOf(t, board(t, app), created.ID), issueTitle, issueURL, "issue")
}
