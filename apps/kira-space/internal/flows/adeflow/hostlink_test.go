package adeflow_test

import (
	"os"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

func TestHostLink(t *testing.T) {
	f := newHostLinkFixture(t, false)
	app := f.app
	const pr11 = "https://github.com/acme/api/pull/11/files"

	// Contract ade-host-link: tests/ui/ade-v2-add-link.spec.ts reads these.
	args := adewire.HostLinkArgs{URL: pr11}
	app.Contract(t, "ade-host-link", "args:AdeTaskService.ResolveHostLink", args)
	got, err := app.W.AdeTask.ResolveHostLink(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if got.CodeRepoID != f.repoID || got.Remote != "origin" || got.Branch != "feat/login" || got.Fork ||
		got.ChangeRequest == nil || got.ChangeRequest.Number != 11 || got.OnTaskID != "" {
		t.Fatalf("resolve PR 11 = %+v", got)
	}
	app.Contract(t, "ade-host-link", "AdeTaskService.ResolveHostLink#pr", got, flowharness.Mask("codeRepoId"))
	if _, err := f.clone.GitErr("rev-parse", "--verify", "-q", "refs/heads/feat/login"); err == nil {
		t.Fatal("resolve created a local branch")
	}

	fork, err := f.resolve(t, "https://github.com/acme/api/pull/12")
	if err != nil || !fork.Fork || fork.HeadOwner != "forker" || fork.Branch != "forker/main" || fork.Author != "sara" {
		t.Fatalf("resolve PR 12 = %+v, %v", fork, err)
	}
	app.Contract(t, "ade-host-link", "AdeTaskService.ResolveHostLink#fork", fork, flowharness.Mask("codeRepoId"))

	addArgs := adewire.HostLinkArgs{URL: "https://github.com/acme/api/pull/11"}
	app.Contract(t, "ade-host-link", "args:AdeTaskService.AddHostLink", addArgs)
	res, err := app.W.AdeTask.AddHostLink(ctx, addArgs)
	if err != nil {
		t.Fatal(err)
	}
	if res.Task.Kind != "task" || res.Task.Title != "Fix login" || res.Task.HostURL != "https://github.com/acme/api/pull/11" || res.Branch.Kind != "mine" {
		t.Fatalf("add PR 11 = task %+v branch kind %q", res.Task, res.Branch.Kind)
	}
	app.Contract(t, "ade-host-link", "AdeTaskService.AddHostLink#pr", res,
		flowharness.Mask("id", "createdAt", "branchIds", "codeRepoId", "taskId", "worktree", "tip", "base", "baseBranchId", "addedAt", "conflictCheck"))
	deadline := time.Now().Add(10 * time.Second)
	var br adewire.Branch
	for {
		br = branchOf(t, board(t, app), res.Task.ID, f.repoID)
		if br.Worktree != "" || time.Now().After(deadline) {
			break
		}
		time.Sleep(50 * time.Millisecond)
	}
	if fi, err := os.Stat(br.Worktree); err != nil || !fi.IsDir() {
		t.Fatalf("worktree %q: %v", br.Worktree, err)
	}
	// The host slot's row reads as its ref until the host cache names the change request: untitled,
	// mono, repo behind the link.
	slot := artifactsOf(t, app, res.Task.ID)
	app.Contract(t, "ade-host-link", "AdeTaskService.Artifacts#slot", slot, flowharness.Mask("id", "createdAt", "worktree", "ref"))
	var onSlot []adewire.Artifact
	for _, a := range slot.Artifacts {
		if a.URL == res.Task.HostURL {
			onSlot = append(onSlot, a)
		}
	}
	want := adewire.LinkFace{Host: "github.com/acme/api", HostKind: "code", Primary: "api#11", Mono: true}
	if len(onSlot) != 1 || onSlot[0].Category != "changeRequest" || onSlot[0].Face != want {
		t.Fatalf("slot rows = %+v, want one change request with face %+v", onSlot, want)
	}

	again, err := f.resolve(t, pr11)
	if err != nil || again.OnTaskID != res.Task.ID {
		t.Fatalf("resolve after add = %+v, %v, want onTaskId %s", again, err, res.Task.ID)
	}
	if _, err := app.W.AdeTask.AddHostLink(ctx, addArgs); err == nil {
		t.Fatal("second add succeeded, want branch-on-task refusal")
	}

	review, err := app.W.AdeTask.AddHostLink(ctx, adewire.HostLinkArgs{URL: "https://github.com/acme/api/pull/12"})
	if err != nil {
		t.Fatal(err)
	}
	rb := branchOf(t, board(t, app), review.Task.ID, f.repoID)
	if review.Task.Kind != "review" || review.Task.Owner != "Sara" || rb.Kind != "review" || rb.Worktree != "" {
		t.Fatalf("fork add = task %q owner %q branch %q worktree %q", review.Task.Kind, review.Task.Owner, rb.Kind, rb.Worktree)
	}
	if tip := f.clone.Git("rev-parse", "forker/main"); tip != f.forkTip {
		t.Fatalf("forker/main = %s, want fork tip %s", tip, f.forkTip)
	}

	spoof, err := app.W.AdeTask.AddHostLink(ctx, adewire.HostLinkArgs{URL: "https://github.com/acme/api/pull/14"})
	if err != nil {
		t.Fatal(err)
	}
	sb := branchOf(t, board(t, app), spoof.Task.ID, f.repoID)
	if spoof.Task.Kind != "review" || sb.Kind != "review" || sb.Worktree != "" {
		t.Fatalf("spoofed fork add = task %q branch %q worktree %q, want review without worktree", spoof.Task.Kind, sb.Kind, sb.Worktree)
	}

	// A task holds one branch per repo, so the tree link joins a task with no repo yet.
	bare := createTask(t, app, "Manual")
	attached, err := app.W.AdeTask.AddHostLink(ctx, adewire.HostLinkArgs{URL: "https://github.com/acme/api/tree/feat/x/src/app", TaskID: bare.ID})
	if err != nil || attached.Task.ID != bare.ID || attached.Branch.Name != "feat/x" {
		t.Fatalf("tree add = %+v, %v, want feat/x on task %s", attached.Branch, err, bare.ID)
	}

	for url, want := range map[string]string{
		"https://github.com/acme/api/pull/13":   "already merged",
		"https://github.com/acme/api/pull/99":   "not found",
		"https://github.com/other/thing/pull/1": "No repo in your workspace",
		"https://github.com/acme/api/issues/5":  "names no branch",
		"https://example.com/acme/api/pull/1":   "paste a",
		"https://github.com/acme/api/tree/main": "main branch",
	} {
		if _, err := f.resolve(t, url); err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("resolve %s: err %v, want %q", url, err, want)
		}
	}
}

func TestHostLinkUnauthenticated(t *testing.T) {
	f := newHostLinkFixture(t, true)
	if _, err := f.resolve(t, "https://github.com/acme/api/pull/11"); err == nil || !strings.Contains(err.Error(), "gh auth login") {
		t.Fatalf("resolve PR unauthenticated: %v, want gh auth login", err)
	}
	got, err := f.resolve(t, "https://github.com/acme/api/tree/feat/login")
	if err != nil || got.Branch != "feat/login" {
		t.Fatalf("resolve tree unauthenticated = %+v, %v", got, err)
	}
}
