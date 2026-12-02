package ade

import (
	"context"
	"errors"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

func toolErrText(t *testing.T, err error) string {
	t.Helper()
	var te agentmcp.ToolError
	if !errors.As(err, &te) {
		t.Fatalf("err = %v; want an agentmcp.ToolError", err)
	}
	return te.Error()
}

func TestSpaceTools_declareIsAdditiveAndIdempotent(t *testing.T) {
	e := newEngine(t, nil)
	e.repo("api")
	e.repo("web")
	e.workflow(flowYAML(agentStep("first", "")))
	id := e.task("api")
	ctx := context.Background()

	info, err := e.board.DeclareRepos(ctx, id, []string{"web", "api"})
	if err != nil {
		t.Fatal(err)
	}
	if len(info.Repos) != 2 {
		t.Fatalf("repos = %+v; want api and web", info.Repos)
	}
	if _, err := e.board.DeclareRepos(ctx, id, []string{"web"}); err != nil {
		t.Fatalf("second declare: %v", err)
	}
	branches, _ := e.repos.AdeTasks.BranchesLive()
	var agent int
	for _, b := range branches {
		if b.TaskID == id && b.Origin == model.AdeBranchOriginAgent {
			agent++
		}
	}
	if agent != 1 {
		t.Fatalf("%d agent-origin branches; want 1 (web only)", agent)
	}
	_, err = e.board.DeclareRepos(ctx, id, []string{"nope"})
	if msg := toolErrText(t, err); !strings.Contains(msg, "Agents > Repositories") || !strings.Contains(msg, "api") {
		t.Fatalf("unknown repo message = %q", msg)
	}
}

func (e *engine) branch(t *testing.T, taskID, repo string) model.AdeTaskBranch {
	t.Helper()
	sb, err := e.repos.AdeTasks.GetBranch(branchOf(t, e, taskID, repo))
	if err != nil {
		t.Fatal(err)
	}
	return sb
}

func TestSpaceTools_startRunCreatesNoBranch(t *testing.T) {
	e := newEngine(t, map[string][]string{"*": {"done"}})
	e.repo("api")
	e.workflow("id: flow\nname: Flow\nsteps:\n" + agentStep("first", ""))
	id := e.task("api")
	if _, err := e.board.StartRun(context.Background(), adewire.StartRunArgs{TaskID: id}); err != nil {
		t.Fatal(err)
	}
	e.waitRun(id, "first/api", model.AdeRunDone)
	if sb := e.branch(t, id, "api"); sb.Name != "" {
		t.Fatalf("StartRun created branch %q; want none", sb.Name)
	}
}
