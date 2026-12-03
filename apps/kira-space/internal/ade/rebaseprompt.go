package ade

import (
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// rebasePromptText is the one rebase prompt: the preview shows it, the run sends it; the report
// suffix is appended separately.
func rebasePromptText(src llmprompts.Source, spec model.AdeRebaseSpec) string {
	if len(spec.Stack) == 0 {
		return ""
	}
	stack := make([]llmprompts.RebaseStackVar, len(spec.Stack))
	for i, st := range spec.Stack {
		stack[i] = llmprompts.RebaseStackVar{
			Name: st.Name, Worktree: st.Worktree, ParentRef: st.ParentRef, ParentName: st.ParentName, ParentBefore: st.ParentBefore,
		}
	}
	return llmprompts.AdeRebasePrompt.Text(src, llmprompts.RebaseVars{
		Repo: spec.Repo, Onto: spec.OntoName, Remote: spec.Remote, Review: spec.Review,
		Autostash: spec.Autostash, Push: spec.Push, Stack: stack,
	})
}

// rebaseRunPrompt is what the agent receives: the message plus the report suffix.
func rebaseRunPrompt(src llmprompts.Source, message string) string {
	return strings.TrimRight(message, "\n") + "\n\n" + agentmcp.RebaseReport(src)
}
