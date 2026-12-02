package execcmd

import "regexp"

// Consequence notes shown beside flags on the approval card. English, like Summary and Detail labels.

func rx(s string) *regexp.Regexp { return regexp.MustCompile(s) }

var kubectlNotes = []FlagNote{
	{Long: "all-namespaces", Text: "Every namespace the context can reach, not one."},
	{Long: "dry-run", Text: "Dry run: nothing is changed."},
	{Long: "replicas", Value: rx(`^0$`), Text: "Scales to zero: every pod of it stops."},
	{Long: "filename", Verbs: []string{"delete"}, Text: "Deletes every object the file names."},
}

var kubectlOutsideNotes = []FlagNote{
	{Long: "grace-period", Value: rx(`^0$`), Text: "Pods are killed at once: no graceful shutdown."},
	{Long: "force", Text: "Does not wait for the kubelet; the pod may keep running on its node."},
	{Long: "all", Verbs: []string{"delete"}, Text: "Deletes every object of that kind in the namespace."},
}

var dockerPruneVerbs = []string{"system prune", "image prune", "volume prune", "network prune"}

var dockerNotes = []FlagNote{
	{Long: "rm", Text: "Container is deleted on exit; its filesystem is lost."},
	{Long: "volume", Value: rx(`:ro$`), Text: "Host path mounted read-only."},
	{Long: "volume", Text: "Host path mounted read-write: the container can change these files."},
	{Long: "publish", Text: "Opens a host port to the host's network."},
	{Long: "force", Verbs: []string{"rm"}, Text: "Removes running containers without stopping them first."},
	{Long: "force", Verbs: []string{"rmi"}, Text: "Removes images even when containers use them."},
	{Long: "force", Verbs: dockerPruneVerbs, Text: "Skips docker's own prompt: this approval is the only check."},
	{Long: "volumes", Verbs: []string{"rm"}, Text: "Also deletes the container's anonymous volumes."},
	{Long: "all", Verbs: dockerPruneVerbs, Text: "Also removes every unused image, not only dangling ones."},
	{Long: "env", Text: "Visible to anyone who can `docker inspect` it."},
	{Long: "no-cache", Text: "Rebuilds every layer."},
}

var dockerOutsideNotes = []FlagNote{
	{Long: "privileged", Text: "Full device and kernel access: the container can take over the host."},
	{Long: "network", Value: rx(`^host$`), Text: "Shares the host's network stack."},
	{Long: "pid", Value: rx(`^host$`), Text: "Sees and can signal every host process."},
}

var ghNotes = []FlagNote{
	{Long: "squash", Text: "All commits become one commit on the base branch."},
	{Long: "rebase", Text: "Commits are replayed on the base branch; new SHAs."},
	{Long: "merge", Verbs: []string{"pr merge"}, Text: "Merge commit on the base branch."},
	{Long: "delete-branch", Text: "Deletes the head branch after the merge."},
	{Long: "auto", Text: "Merges later, once checks pass, without asking again."},
	{Long: "yes", Text: "Skips gh's own prompt."},
	{Long: "paginate", Text: "Fetches every page: one request per page."},
	{Long: "method", Value: rx(`^DELETE$`), Text: "Sends a DELETE."},
}

var ghOutsideNotes = []FlagNote{
	{Long: "admin", Text: "Bypasses branch protection."},
}

var curlNotes = []FlagNote{
	{Long: "location", Text: "Follows redirects; each hop is checked against the rules."},
}

// gitNotes name flags by canonical name (the first spelling of its table entry, dashes stripped).
var gitNotes = []FlagNote{
	{Long: "force", Verbs: []string{"worktree remove"}, Text: "Discards uncommitted changes in that worktree."},
	{Long: "force", Verbs: []string{"clean"}, Text: "Deletes untracked files; git cannot restore them."},
	{Long: "x", Verbs: []string{"clean"}, Text: "Also deletes ignored files (build output, .env)."},
	{Long: "d", Verbs: []string{"clean"}, Text: "Also deletes untracked directories."},
	{Long: "D", Verbs: []string{"branch"}, Text: "Deletes the branch even when it is not merged."},
	{Long: "delete", Verbs: []string{"push"}, Text: "Deletes the remote branch."},
	{Long: "squash", Verbs: []string{"merge"}, Text: "Stages the merge as one change; no merge commit."},
	{Long: "no-ff", Text: "Always creates a merge commit."},
	{Long: "set-upstream", Verbs: []string{"push"}, Text: "Sets the upstream of the local branch."},
}

var gitOutsideNotes = []FlagNote{
	{Long: "force", Short: "f", Verbs: []string{"push"}, Text: "Overwrites remote history."},
}

// gitRoles maps a git flag's canonical name to its role; others read as behaviour.
var gitRoles = map[string]Role{
	"dir":   RoleTarget,
	"quiet": RoleOutput, "verbose": RoleOutput, "stat": RoleOutput, "patch": RoleOutput,
	"porcelain": RoleOutput, "name-only": RoleOutput,
}
