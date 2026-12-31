package adeflow_test

import (
	"encoding/json"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/repocfg"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A Space launch carries no block of Kira's on any channel (flag or settings): the only deny is
// the owner's own settings.yaml rule. Hooks are the event shim; no compaction reminder under
// SessionStart.
func TestSpaceLaunchNoKiraBlocks(t *testing.T) {
	for _, tc := range []struct {
		name, yaml string
		wantDeny   []string
	}{
		{name: "no owner settings"},
		{name: "owner deny passes through", yaml: "permissions:\n  deny: [\"Bash(rm:*)\"]\n", wantDeny: []string{"Bash(rm:*)"}},
	} {
		t.Run(tc.name, func(t *testing.T) {
			f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
			if tc.yaml != "" {
				svc := f.app.W.AgentSettingsSvc
				cur, err := svc.Get()
				if err != nil {
					t.Fatal(err)
				}
				if _, err := svc.Save(agentcfg.SaveArgs{Text: tc.yaml, BaseHash: cur.Hash}); err != nil {
					t.Fatalf("Save: %v", err)
				}
			}
			f.run(t, "feat/api-settings")

			args := fakeFile(t, f.app, "api-1.args")
			for _, flag := range []string{"--permission-mode", "--dangerously-skip-permissions"} {
				if strings.Contains(args, flag) {
					t.Errorf("launch args = %q, want no %s", args, flag)
				}
			}
			// Kira's sole own deny: the read-only files of the task folder.
			for _, rule := range disallowedRules(t, args) {
				if !strings.HasSuffix(rule, "/README.md)") && !strings.HasSuffix(rule, "/task.yaml)") && !strings.HasSuffix(rule, "/state.yaml)") {
					t.Errorf("launch denies %q, want only Kira's task files", rule)
				}
			}
			var doc struct {
				Permissions struct {
					Deny        []string `json:"deny"`
					DefaultMode string   `json:"defaultMode"`
				} `json:"permissions"`
				Hooks map[string][]struct {
					Hooks []struct {
						Command string `json:"command"`
					} `json:"hooks"`
				} `json:"hooks"`
			}
			if err := json.Unmarshal([]byte(fakeFile(t, f.app, "api-1.settings")), &doc); err != nil {
				t.Fatal(err)
			}
			if !slices.Equal(doc.Permissions.Deny, tc.wantDeny) || doc.Permissions.DefaultMode != "" {
				t.Errorf("permissions = %+v, want deny %v and no defaultMode", doc.Permissions, tc.wantDeny)
			}
			shim := doc.Hooks["PreToolUse"][0].Hooks[0].Command
			for _, h := range doc.Hooks["SessionStart"] {
				for _, c := range h.Hooks {
					if c.Command != shim {
						t.Errorf("SessionStart hook %q, want only the event shim %q", c.Command, shim)
					}
				}
			}
		})
	}
}

func TestAgentCommitReachesBoard(t *testing.T) {
	commit := "echo agent > agent.txt && git add -A && git commit -q -m 'agent change'"
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done", Sh: commit}})
	app := f.app
	f.run(t, "feat/api-work")

	br := branchOf(t, board(t, app), f.taskID, f.repoID)
	if br.Ahead != 1 || br.Dirty == nil || len(br.Dirty) != 0 {
		t.Fatalf("branch after the agent commit = ahead %d dirty %+v, want the one agent commit and a clean tree", br.Ahead, br.Dirty)
	}

	// The remote moves on, the worktree rebases: pushing needs a lease-checked force push.
	gitOut(t, br.Worktree, "push", "-q", "-u", "origin", "feat/api-work")
	other := f.bare.Clone(filepath.Join(app.Work, "other"))
	other.Commit("main moves", map[string]string{"m.txt": "m\n"})
	other.Git("push", "-q", "origin", "main")
	gitOut(t, br.Worktree, "fetch", "-q")
	gitOut(t, br.Worktree, "rebase", "-q", "origin/main")
	// Plain git moved the refs: the board snapshot serves until the watcher reports them.
	testx.WaitUntil(t, waitFor, func() bool {
		b := branchOf(t, board(t, app), f.taskID, f.repoID)
		return b.UpstreamAhead == 2 && b.UpstreamBehind == 1
	})
	br = branchOf(t, board(t, app), f.taskID, f.repoID)
	if br.UpstreamAhead != 2 || br.UpstreamBehind != 1 || br.Behind != 0 {
		t.Fatalf("diverged branch = upstream %d/%d behind %d, want 2/1 and rebased onto main", br.UpstreamAhead, br.UpstreamBehind, br.Behind)
	}
	if !board(t, app).Plan.Unpushed[br.ID] {
		t.Fatal("plan does not flag the rebased branch as unpushed")
	}
	res, err := app.W.AdeTask.ForcePush(ctx, adewire.BranchArgs{BranchID: br.ID})
	if err != nil || res.Error != nil {
		t.Fatalf("ForcePush = %+v, %v", res, err)
	}
	if remoteTip, local := f.bare.Git("rev-parse", "refs/heads/feat/api-work"), gitOut(t, br.Worktree, "rev-parse", "HEAD"); remoteTip != local {
		t.Fatalf("remote branch tip %s, want the rebased local tip %s", remoteTip, local)
	}

	// The branch lands in the develop integration branch first: RecordMerge notes it.
	other.Git("fetch", "-q")
	other.Git("checkout", "-q", "-b", "develop", "origin/main")
	other.Git("merge", "-q", "--no-ff", "-m", "merge feature into develop", "origin/feat/api-work")
	other.Git("push", "-q", "origin", "develop")
	setRepoFile(t, app, f.repoID, func(rf *repocfg.File) { rf.IntegrationBranches = []string{"develop"} })
	if err := app.W.AdeTask.RecordMerge(ctx, adewire.RecordMergeArgs{BranchID: br.ID, Target: "develop"}); err == nil {
		t.Fatal("RecordMerge accepted a develop the local repo has not fetched yet")
	}
	f.repo.Git("fetch", "-q")
	if err := app.W.AdeTask.RecordMerge(ctx, adewire.RecordMergeArgs{BranchID: br.ID, Target: "main"}); err == nil {
		t.Fatal("RecordMerge accepted a target that is not an integration branch")
	}
	if err := app.W.AdeTask.RecordMerge(ctx, adewire.RecordMergeArgs{BranchID: br.ID, Target: "develop"}); err != nil {
		t.Fatal(err)
	}
	br = branchOf(t, board(t, app), f.taskID, f.repoID)
	if len(br.Integration) != 1 || br.Integration[0].Target != "develop" || br.Integration[0].Status != "merged" || !br.Integration[0].Recorded {
		t.Fatalf("integration after RecordMerge = %+v, want develop merged and recorded", br.Integration)
	}
	if br.MergedIntoMain {
		t.Fatal("branch reports merged into main before main has it")
	}

	// Merging into main on the remote and refreshing marks the branch merged.
	other.Git("checkout", "-q", "main")
	other.Git("merge", "-q", "--no-ff", "-m", "merge feature", "origin/feat/api-work")
	other.Git("push", "-q", "origin", "main")
	refresh, err := app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{f.repoID}})
	if err != nil || refresh.Repos[0].Error != nil {
		t.Fatalf("Refresh = %+v, %v", refresh, err)
	}
	br = branchOf(t, board(t, app), f.taskID, f.repoID)
	if !br.MergedIntoMain || br.MergedAt == nil {
		t.Fatalf("branch after the merge on the remote = %+v, want merged into main", br)
	}
}

// disallowedRules is the values of --disallowedTools in a fake launch's recorded arguments.
func disallowedRules(t *testing.T, args string) []string {
	t.Helper()
	_, rest, ok := strings.Cut(args, "--disallowedTools\n")
	if !ok {
		t.Fatalf("launch args = %q, want the task file denies", args)
	}
	var rules []string
	for _, a := range strings.Split(rest, "\n") {
		if strings.HasPrefix(a, "-") || a == "" {
			break
		}
		rules = append(rules, a)
	}
	return rules
}
