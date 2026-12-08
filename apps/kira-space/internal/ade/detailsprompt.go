package ade

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// filesVars is the prompt's task-files fragment: the folder, the step's draft file when its route
// continues, and a tool-loading sentence. A run passes its branch id, so a step on several branches
// names that branch's draft file; a session passes "".
func (b *TaskBoard) filesVarsFor(tc *taskCtx, stepID, branchID, agentID string, orchestrator bool) llmprompts.FilesVars {
	agent, err := b.agentFor(agentID)
	if err != nil {
		agent = nil
	}
	return b.filesVars(tc, stepID, branchID, agent, orchestrator)
}

func (b *TaskBoard) filesVars(tc *taskCtx, stepID, branchID string, agent harness.Provider, orchestrator bool) llmprompts.FilesVars {
	taskID := tc.task.ID
	if b.files == nil {
		return llmprompts.FilesVars{}
	}
	dir, err := b.filesDir(taskID)
	if err != nil || dir == "" {
		return llmprompts.FilesVars{}
	}
	v := llmprompts.FilesVars{Folder: dir, Proofs: taskfiles.PromptProofLines(b.proofIndex(taskID))}
	if stepID != "" && b.routeContinues(tc, stepID, "") {
		v.Draft = draftRel(stepID, tc.draftTargetOf(stepID, branchID).Slug)
	}
	if l, ok := agent.(harness.ToolLoader); ok {
		v.Load = l.LoadHint(sessionTools(orchestrator)...)
	}
	return v
}

// sessionTools are the Kira tools a stage needs at once: state, plus the orchestrator's
// create_task.
func sessionTools(orchestrator bool) []harness.MCPTool {
	tools := []harness.MCPTool{agentmcp.State}
	if orchestrator {
		tools = append(tools, agentmcp.CreateTask)
	}
	return tools
}
