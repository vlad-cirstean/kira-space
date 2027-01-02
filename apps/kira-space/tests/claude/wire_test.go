package claude

import (
	"path/filepath"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
)

// Shapes of the app's replies that the shared wire copies do not carry.

type stateReply struct {
	Summary string          `json:"summary"`
	Items   []agentmcp.Item `json:"items"`
	Next    string          `json:"next"`
}

type finishReport struct {
	Status, Summary, Reason string
}

type setupInfo struct {
	State string `json:"state"`
	Note  string `json:"note"`
}

type taskRepo struct {
	Repo       string    `json:"repo"`
	CodeRepoID string    `json:"codeRepoId"`
	Branch     *string   `json:"branch"`
	Worktree   string    `json:"worktree"`
	Setup      setupInfo `json:"setup"`
}

type registeredRepo struct {
	Name       string `json:"name"`
	Nickname   string `json:"nickname"`
	CodeRepoID string `json:"codeRepoId"`
	Path       string `json:"path"`
}

type taskInfo struct {
	Title      string           `json:"title"`
	JiraKey    string           `json:"jiraKey"`
	Workflow   string           `json:"workflow"`
	Step       string           `json:"step"`
	Repos      []taskRepo       `json:"repos"`
	Registered []registeredRepo `json:"registered"`
}

// taskWorktreeRoot is the folder the app offers for the worktrees of one task.
func taskWorktreeRoot(home, taskID string) string {
	return filepath.Join(home, "kira-space-wts", taskID)
}
