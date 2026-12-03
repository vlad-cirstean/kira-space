package ade

import (
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/loginshell"
)

type runVars struct {
	Task, Jira, Repo, Branch, Worktree string
	Outside                            bool
}

// substitute fills {task} {jira} {repo} {branch} {worktree} in one pass, so values are not
// re-expanded; quote single-quotes them for shell.
func substitute(text string, v runVars, quote bool) string {
	val := func(s string) string {
		if quote {
			return loginshell.Quote(s)
		}
		return s
	}
	return strings.NewReplacer(
		"{task}", val(v.Task), "{jira}", val(v.Jira), "{repo}", val(v.Repo),
		"{branch}", val(v.Branch), "{worktree}", val(v.Worktree),
	).Replace(text)
}

type promptInput struct {
	Title, JiraKey, JiraURL string
	Vars                    runVars
	Step, Of                int // 1-based position and step count
	Def                     stepDef
	// Message, when non-empty, replaces the composed prompt (the Run dialog's edited text).
	Message string
	// Extra, when non-empty, is added after the body.
	Extra string
	// Notes are the task's user notes, newest first; Handover and HandoverFrom are what the
	// previous stage left. They stay when Message replaces the header.
	Notes, Handover, HandoverFrom string
	Context                       []string
	// Files is the task-folder fragment; zero without a files root.
	Files llmprompts.FilesVars
}

// stepVars maps a run to the step prompt's template variables; Message and the step prompt arrive
// substituted and trimmed.
func stepVars(in promptInput) llmprompts.StepVars {
	v := llmprompts.StepVars{
		Title: in.Vars.Task, JiraKey: in.JiraKey, JiraURL: in.JiraURL,
		Repo: in.Vars.Repo, Branch: in.Vars.Branch, Worktree: in.Vars.Worktree, Outside: in.Vars.Outside,
		StepNumber: in.Step, StepCount: in.Of, StepName: in.Def.Name,
		StepPrompt: strings.TrimRight(substitute(in.Def.Prompt, in.Vars, false), "\n"),
		Extra:      in.Extra, Context: in.Context,
		Finish: agentmcp.FinishVars(resultSpecs(in.Def.Results)),
		Notes:  capNotes(in.Notes), Handover: capNotes(in.Handover), HandoverFrom: in.HandoverFrom, Files: in.Files,
	}
	if in.Message != "" {
		v.Message = strings.TrimRight(substitute(in.Message, in.Vars, false), "\n")
	}
	return v
}

func composePrompt(src llmprompts.Source, in promptInput) string {
	return llmprompts.AdeStepPrompt.Text(src, stepVars(in))
}

// composeResumePrompt is a resumed run's message: the line, the task-files reminder, then the
// finish_step instruction.
func composeResumePrompt(src llmprompts.Source, line string, files llmprompts.FilesVars, results []adewire.StepResult, space bool) string {
	if files.Folder != "" {
		line += "\n" + llmprompts.HeadlessSpaceFiles.Text(src, files)
	}
	finish := agentmcp.FinishInstruction
	if !space { // a review round has no Space grant and finishes with finish_step
		finish = agentmcp.PlainFinishInstruction
	}
	return line + "\n\n" + finish(src, resultSpecs(results)) + "\n"
}

type repoLine struct {
	Nick, Branch, Worktree string
	Base                   string
	ReadOnlyRoot           string
	BranchID               string
	ChangeRequestURL       string
}

func repoLineVars(repos []repoLine) []llmprompts.RepoLineVars {
	out := make([]llmprompts.RepoLineVars, len(repos))
	for i, r := range repos {
		out[i] = llmprompts.RepoLineVars{Repo: r.Nick, Branch: r.Branch, Worktree: r.Worktree, Base: r.Base, ReadOnlyRoot: r.ReadOnlyRoot, ChangeRequestURL: r.ChangeRequestURL}
	}
	return out
}

// composeManualMessage is the first message of a manual step's session; the step prompt sees every
// writable repo.
func composeManualMessage(src llmprompts.Source, step adewire.WorkflowStep, title, jiraKey, jiraURL, notes string, repos []repoLine, folder string, in handoverText, files llmprompts.FilesVars) string {
	v := llmprompts.ManualVars{
		StepName: step.Name, Title: title, JiraKey: jiraKey, JiraURL: jiraURL,
		Notes: capNotes(notes), Repos: repoLineVars(repos), Folder: folder, Outside: step.OutsideRepo, Handover: capNotes(in.Body), HandoverFrom: in.From, Files: files,
	}
	if step.Prompt != "" {
		v.StepPrompt = substitute(step.Prompt, repoVars(title, jiraKey, repos), false)
	}
	return llmprompts.AdeManualMessage.Text(src, v)
}

func repoVars(title, jiraKey string, repos []repoLine) runVars {
	vars := runVars{Task: title, Jira: jiraKey}
	var nicks, names, trees []string
	for _, r := range repos {
		if r.ReadOnlyRoot == "" {
			nicks, names, trees = append(nicks, r.Nick), append(names, r.Branch), append(trees, r.Worktree)
		}
	}
	vars.Repo, vars.Branch, vars.Worktree = strings.Join(nicks, ", "), strings.Join(names, ", "), strings.Join(trees, ", ")
	return vars
}

const reviewNotesMax = 2000

func capNotes(notes string) string {
	if r := []rune(notes); len(r) > reviewNotesMax {
		return string(r[:reviewNotesMax])
	}
	return notes
}

func composeReviewMessage(src llmprompts.Source, title, jiraKey, jiraURL, notes string, repos []repoLine, in handoverText, files llmprompts.FilesVars) string {
	return llmprompts.AdeReviewMessage.Text(src, llmprompts.ReviewVars{
		Title: title, JiraKey: jiraKey, JiraURL: jiraURL, Notes: capNotes(notes), Repos: repoLineVars(repos),
		Handover: capNotes(in.Body), HandoverFrom: in.From, Files: files,
	})
}

// composeStartMessage is the first message of a branch-level Start session; step is "" when the
// workflow has none.
func composeStartMessage(src llmprompts.Source, title, jiraKey, jiraURL string, repo repoLine, step string, context []string, in handoverText, files llmprompts.FilesVars) string {
	return llmprompts.AdeStartMessage.Text(src, llmprompts.StartVars{
		Title: title, JiraKey: jiraKey, JiraURL: jiraURL,
		Repo: repo.Nick, Branch: repo.Branch, Worktree: repo.Worktree, ReadOnlyRoot: repo.ReadOnlyRoot,
		StepName: step, Context: context, Handover: capNotes(in.Body), HandoverFrom: in.From, Files: files,
	})
}
