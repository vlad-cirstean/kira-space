package adeflow_test

import (
	"path/filepath"
	"slices"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// opening task Details never waits on the host. Contract ade-artifacts-open:
// tests/ui/ade-v2-artifacts-open.spec.ts reads these.

const (
	aoScenario = "ade-artifacts-open"
	aoBranch   = "feat/api-work"
	aoPRURL    = "https://forge.test/acme/api/-/merge_requests/7"
)

var aoMask = flowtest.Mask("id", "createdAt", "ref", "taskId", "sessionId", "foundIn")

func aoRefsTask(t *testing.T, taskID string) func(flowtest.Event) bool {
	return func(ev flowtest.Event) bool {
		var p adewire.BoardChangedEvent
		ev.Decode(t, &p)
		return p.Refs && (p.TaskIDs == nil || slices.Contains(p.TaskIDs, taskID))
	}
}

// aoScoped is the push as the confirm job sends it alone: a merged push names no tasks.
func aoScoped(t *testing.T, ev flowtest.Event, taskID string) adewire.BoardChangedEvent {
	var p adewire.BoardChangedEvent
	ev.Decode(t, &p)
	if p.TaskIDs == nil {
		p.TaskIDs = []string{taskID}
	}
	return p
}

// aoCall runs Artifacts and fails if it takes over 3s.
func aoCall(t *testing.T, app *wireapp.App, taskID string) adewire.ArtifactsResult {
	t.Helper()
	type out struct {
		res adewire.ArtifactsResult
		err error
	}
	ch := make(chan out, 1)
	go func() {
		res, err := app.W.AdeTask.Artifacts(ctx, adewire.TaskArgs{TaskID: taskID})
		ch <- out{res, err}
	}()
	select {
	case o := <-ch:
		if o.err != nil {
			t.Fatalf("Artifacts: %v", o.err)
		}
		return o.res
	case <-time.After(3 * time.Second):
		t.Fatal("Artifacts waited on the held host")
	}
	return adewire.ArtifactsResult{}
}

func TestArtifactsOpen(t *testing.T) {
	forge := fakehost.New()
	forge.AddChangeRequest(githost.ChangeRequest{
		Number: 7, Title: "Fix login", State: "open", HeadRef: aoBranch, HeadOwner: "acme", BaseRef: "main", URL: aoPRURL,
	})
	app := wireapp.New(t, wireapp.WithGitHost(forge), wireapp.WithoutGh())
	repo, _ := app.CloneWithMain(filepath.Join(app.Work, "api"))
	rec := app.ImportRepo(t, repo.Dir)
	gitOut(t, repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")
	gitOut(t, repo.Dir, "branch", aoBranch)
	task := createTask(t, app, "Fix login", rec.ID)
	if _, err := app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: rec.ID, Name: aoBranch, TaskID: task.ID}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: "Runbook https://wiki.example/runbook"}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: task.ID, Body: "See https://notes.example/design for the plan."}); err != nil {
		t.Fatal(err)
	}
	opts := []flowtest.ContractOption{aoMask, flowtest.Replace(task.ID, "T_alerts")}
	refsTask := aoRefsTask(t, task.ID)

	// 1. Cold host cache, host held: call returns stored, notes and branch rows, no PR, no gap.
	app.Restart()
	release := forge.Hold()
	mark := app.Events.Mark()
	cold := aoCall(t, app, task.ID)
	if _, ok := findArtifact(cold, "link", "Runbook"); !ok {
		t.Fatalf("cold answer lacks the stored link: %+v", cold.Artifacts)
	}
	if a, ok := findArtifact(cold, "link", "notes.example/design"); !ok || a.Source != "notes" {
		t.Fatalf("cold answer lacks the notes link: %+v", cold.Artifacts)
	}
	if a, ok := findArtifact(cold, "branch", aoBranch); !ok || a.Source != "git" {
		t.Fatalf("cold answer lacks the branch: %+v", cold.Artifacts)
	}
	if _, ok := findArtifact(cold, "changeRequest", "Fix login"); ok {
		t.Fatalf("cold answer lists the PR before the host answered: %+v", cold.Artifacts)
	}
	if len(cold.Gaps) != 0 {
		t.Fatalf("cold gaps = %+v, want none", cold.Gaps)
	}
	app.Contract(t, aoScenario, "AdeTaskService.Artifacts#cold", cold, opts...)

	// 2. Released: the job pushes the task with refs once.
	release()
	testx.WaitUntil(t, waitFor, func() bool {
		_, ok := findArtifact(aoCall(t, app, task.ID), "changeRequest", "Fix login")
		return ok
	})
	ev := app.Events.WaitAfter(t, mark, adewire.ChannelBoard, refsTask, waitFor)
	app.Contract(t, aoScenario, "event:kira:adetask:board#hostRefresh", aoScoped(t, ev, task.ID), opts...)
	warm := aoCall(t, app, task.ID)
	if a, ok := findArtifact(warm, "changeRequest", "Fix login"); !ok || a.Status != "open" || a.URL != aoPRURL || a.Source != "host" {
		t.Fatalf("warm answer lacks the PR: %+v", warm.Artifacts)
	}
	app.Contract(t, aoScenario, "AdeTaskService.Artifacts#warm", warm, opts...)

	testx.WaitUntil(t, waitFor, boardIdle(t, app)) // the push of step 2 and the first confirm settled
	mark = app.Events.Mark()
	again := aoCall(t, app, task.ID)
	if len(again.Artifacts) != len(warm.Artifacts) {
		t.Fatalf("second answer = %+v, want %+v", again.Artifacts, warm.Artifacts)
	}
	// Idle: the answer's own confirm job ran and any push it raised passed its window and was sent.
	testx.WaitUntil(t, waitFor, boardIdle(t, app))
	for _, ev := range app.Events.Since(mark, adewire.ChannelBoard) {
		if refsTask(ev) {
			t.Fatalf("an unchanged answer pushed %s", ev.Data)
		}
	}

	// 4. Host signed out: no gap at first, then a scoped push, then the gap.
	forge.SetOffline(true)
	app.Restart()
	mark = app.Events.Mark()
	first := aoCall(t, app, task.ID)
	if len(first.Gaps) != 0 {
		t.Fatalf("first answer gaps = %+v, want none: the host kind is not known yet", first.Gaps)
	}
	app.Events.WaitAfter(t, mark, adewire.ChannelBoard, refsTask, waitFor)
	testx.WaitUntil(t, waitFor, func() bool {
		gaps := aoCall(t, app, task.ID).Gaps
		return len(gaps) == 1 && gaps[0].Source == "host" && gaps[0].Repo == "api"
	})

	// 5. A call during the confirm job's host wait is not dropped: the job confirms again and
	// pushes.
	forge.SetOffline(false)
	app.Restart()
	release = forge.Hold()
	mark = app.Events.Mark()
	aoCall(t, app, task.ID)
	aoCall(t, app, task.ID)
	release()
	app.Events.WaitAfter(t, mark, adewire.ChannelBoard, refsTask, waitFor)
	testx.WaitUntil(t, waitFor, func() bool {
		_, ok := findArtifact(aoCall(t, app, task.ID), "changeRequest", "Fix login")
		return ok
	})
}

// boardIdle reports whether the task board has no job running or queued.
func boardIdle(t *testing.T, app *wireapp.App) func() bool {
	return func() bool {
		t.Helper()
		state, err := app.Test.BoardState(ctx, testseam.BoardStateArgs{})
		if err != nil {
			t.Fatalf("BoardState: %v", err)
		}
		return state.Idle
	}
}
