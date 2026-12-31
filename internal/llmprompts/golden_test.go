package llmprompts

import (
	"flag"
	"os"
	"path/filepath"
	"testing"
)

var update = flag.Bool("update", false, "rewrite the golden files from the current defaults")

// Golden files hold the current defaults rendered over fixed inputs; regenerate with -update after
// an intended default change and review the diff.

func TestGolden(t *testing.T) {
	stack1 := []RebaseStackVar{{Name: "feat/login", Worktree: "/wt/kira-space/feat-login", ParentRef: "origin/main"}}
	stack3 := []RebaseStackVar{
		{Name: "feat/a", Worktree: "/wt/kira-space/feat-a", ParentRef: "origin/main"},
		{Name: "feat/b", Worktree: "/wt/kira-space/feat-b", ParentRef: "feat/a", ParentName: "feat/a", ParentBefore: "1a2b3c4"},
		{Name: "feat/c", Worktree: "/wt/kira-space/feat-c", ParentRef: "feat/b", ParentName: "feat/b", ParentBefore: "5d6e7f8"},
	}
	rebase := func(v RebaseVars) RebaseVars {
		v.Repo, v.Onto = "kira-space", "origin/main"
		return v
	}
	const jiraKey, jiraURL = "KIRA-42", "https://jira.example.com/browse/KIRA-42"

	cases := []struct {
		name string
		p    ID
		v    any
	}{
		{"ade.rebase.prompt.single-nopush", AdeRebasePrompt.id, rebase(RebaseVars{Stack: stack1})},
		{"ade.rebase.prompt.single-remote-push", AdeRebasePrompt.id, rebase(RebaseVars{Stack: stack1, Remote: "origin", Push: true})},
		{"ade.rebase.prompt.stack3-autostash-nopush", AdeRebasePrompt.id, rebase(RebaseVars{Stack: stack3, Autostash: true})},
		{"ade.rebase.prompt.stack3-remote-review-push", AdeRebasePrompt.id, rebase(RebaseVars{Stack: stack3, Remote: "origin", Review: "review/feat-c", Push: true})},
		{"ade.rebase.prompt.single-review-autostash", AdeRebasePrompt.id, rebase(RebaseVars{Stack: stack1, Review: "review/feat-login", Autostash: true})},

		{"ade.start.message.step", AdeStartMessage.id, StartVars{
			Title: "Add login form", JiraKey: jiraKey, JiraURL: jiraURL, Repo: "kira-space", Branch: "feat/a",
			Worktree: "/wt/kira-space/feat-a", StepName: "Implement", Worktrees: "/wt/t1",
		}},
		{"ade.start.message.handover", AdeStartMessage.id, StartVars{
			Title: "Add login form", Repo: "kira-space", Branch: "feat/a", Worktree: "/wt/kira-space/feat-a",
			Handover: "Form wired; validation missing.", HandoverFrom: "Design",
		}},
		{"ade.start.message.readonly-nostep", AdeStartMessage.id, StartVars{Title: "Add login form", Repo: "docs", ReadOnlyRoot: "/repos/docs"}},
		{"ade.kira.request.full", AdeKiraRequest.id, KiraRequestVars{Request: "rebase", Branch: "feat/login", Body: "Rebase onto origin/main.", Conflicts: "- a.go", Operation: "rebase", Tried: "- rebase"}},
		{"ade.orchestrator.restart.full", AdeOrchestratorRestart.id, OrchestratorRestartVars{Attempt: 1, Max: 3, Reason: "exit code 1", Playbook: "Feature", Timeline: "- step 1 finished", Steps: "1. Plan"}},
		{"ade.stop.sync.full", AdeStopSync.id, StopSyncVars{Undecided: []string{"Implement"}}},
		{"ade.merge.prompt.push", AdeMergePrompt.id, MergeVars{Repo: "kira-space", Branch: "feat/login", Target: "develop", Remote: "origin", Push: true}},
		{"ade.merge.prompt.nopush", AdeMergePrompt.id, MergeVars{Repo: "kira-space", Branch: "feat/login", Target: "develop", Remote: "origin"}},

		{"ade.review.forward.message.full", AdeReviewForwardMessage.id, reviewRoundExample},
		{"ade.review.forward.message.approve", AdeReviewForwardMessage.id, ReviewRoundVars{Repo: "kira-space", Branch: "feat/login", Base: "main", Approve: true}},

		{"run.resume.line.space", RunResumeLine.id, ResumeVars{App: "Space"}},
		{"restore.continue.line", RestoreContinueLine.id, NoVars{}},
		{"space.compact.reminder", SpaceCompactReminder.id, ReminderVars{Folder: "/home/me/.kira-space/tasks/t1", Worktrees: "/wt/t1", Steps: "[x] 1 Plan\n[>] 2 Build", Orchestrator: true, Playbooks: "/home/me/.kira-space/config/workflows"}},
		{"space.compact.reminder.step", SpaceCompactReminder.id, ReminderVars{Folder: "/home/me/.kira-space/tasks/t1", Worktrees: "/wt/t1", Steps: "[x] 1 Plan\n[>] 2 Build"}},

		{"space.session.brief.agent", SpaceSessionBrief.id, BriefVars{
			Title: "Add login form", Name: "Implement", Repo: RepoLineVars{Repo: "kira-space", Branch: "feat/a", Worktree: "/wt/kira-space/feat-a"},
			Cwd: "/wt/kira-space/feat-a", Step: "Implement", Goal: "Form validates.", Folder: "/home/me/.kira-space/tasks/t1", Worktrees: "/wt/t1",
			Draft: "/home/me/.kira-space/tasks/t1/handovers/draft-Implement.md",
		}},
		{"space.session.brief.child", SpaceSessionBrief.id, BriefVars{
			Title: "Fix token refresh", Kind: "review", Owner: "Sara", Cwd: "/home/me/.kira-space/tasks/t2", ParentTitle: "Add login form",
			ParentFolder: "/home/me/.kira-space/tasks/t1", Folder: "/home/me/.kira-space/tasks/t2", Playbooks: "/home/me/.kira-space/config/workflows",
		}},
		{"headless.tool.create_task.at-once", HeadlessToolCreateTask.id, CreateTaskVars{}},
		{"headless.tool.create_task.confirm", HeadlessToolCreateTask.id, CreateTaskVars{Confirm: true}},

		{"host.ops", HostOps.id, HostOpsVars{Host: "dev-box", Work: "/kira/work"}},
		{"ade.manual.sandboxNote.write-allowlist", AdeManualSandboxNote.id, SandboxNoteVars{Access: "write", Worktree: "/wt/kira-space/feat-login", Hosts: []string{"example.com", "*.pkg.dev"}, Enforced: true}},
		{"ade.manual.sandboxNote.write-netoff", AdeManualSandboxNote.id, SandboxNoteVars{Access: "write", Worktree: "/wt/kira-space/feat-login", Read: []string{"/specs/payments"}, Enforced: true}},
	}
	files, err := filepath.Glob("testdata/golden/*.txt")
	if err != nil {
		t.Fatal(err)
	}
	if len(files) != len(cases) {
		t.Fatalf("%d golden files, %d cases", len(files), len(cases))
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			path := filepath.Join("testdata", "golden", c.name+".txt")
			got := Render(Defaults(), c.p, c.v)
			if *update {
				if err := os.WriteFile(path, []byte(got), 0o644); err != nil {
					t.Fatal(err)
				}
				return
			}
			want, err := os.ReadFile(path)
			if err != nil {
				t.Fatal(err)
			}
			if got != string(want) {
				t.Fatalf("render differs from golden\n got: %q\nwant: %q", got, want)
			}
		})
	}
}
