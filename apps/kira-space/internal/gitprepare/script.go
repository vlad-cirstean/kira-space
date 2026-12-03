package gitprepare

import "github.com/kirathecat/kira-studio/internal/loginshell"

// Vars is the only channel for app values into the script; WorktreeBranch "" (detached) omits
// KIRA_WORKTREE_BRANCH.
type Vars struct {
	WorktreePath   string
	WorktreeBranch string
	RepoRoot       string
	RepoCommonDir  string
}

// BuildEnv builds the child's whole environment: base scrubbed of loginshell.ScrubGitEnv names,
// then hygiene values and five KIRA_* values.
func BuildEnv(base []string, vars Vars) []string {
	env := append(make([]string, 0, len(base)+9), loginshell.ScrubGitEnv(base)...)

	env = append(env,
		"GIT_TERMINAL_PROMPT=0",
		"NO_COLOR=1",
		"TERM=dumb",
		"KIRA_PREPARE=1",
		"KIRA_WORKTREE_PATH="+vars.WorktreePath,
		"KIRA_REPO_ROOT="+vars.RepoRoot,
		"KIRA_REPO_COMMON_DIR="+vars.RepoCommonDir,
	)
	if vars.WorktreeBranch != "" {
		env = append(env, "KIRA_WORKTREE_BRANCH="+vars.WorktreeBranch)
	}
	return env
}
