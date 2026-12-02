package execcmd

import "regexp"

// Consequence notes shown beside flags on the approval card. English.

func rx(s string) *regexp.Regexp { return regexp.MustCompile(s) }

var kubectlNotes = []FlagNote{
	{Long: "all-namespaces", Text: "Every namespace the context can reach, not one.", Tone: ToneWarn},
	{Long: "dry-run", Text: "Dry run: nothing is changed.", Tone: ToneOK},
	{Long: "replicas", Value: rx(`^0$`), Text: "Scales to zero: every pod of it stops.", Tone: ToneError},
}

var kubectlOutsideNotes = []FlagNote{
	{Long: "grace-period", Value: rx(`^0$`), Text: "Pods are killed at once: no graceful shutdown.", Tone: ToneError},
	{Long: "force", Text: "Does not wait for the kubelet; the pod may keep running on its node.", Tone: ToneError},
	{Long: "all", Verbs: []string{"delete"}, Text: "Deletes every object of that kind in the namespace.", Tone: ToneError},
}

var dockerPruneVerbs = []string{"system prune", "image prune", "volume prune", "network prune"}

var dockerNotes = []FlagNote{
	{Long: "rm", Text: "Container is deleted on exit; its filesystem is lost.", Tone: ToneWarn},
	{Long: "volume", Value: rx(`:ro$`), Text: "Host path mounted read-only.", Tone: ToneOK},
	{Long: "volume", Text: "Host path mounted read-write: the container can change these files.", Tone: ToneWarn},
	{Long: "publish", Text: "Opens a host port to the host's network.", Tone: ToneWarn},
	{Long: "force", Verbs: []string{"rm"}, Text: "Removes running containers without stopping them first.", Tone: ToneError},
	{Long: "force", Verbs: []string{"rmi"}, Text: "Removes images even when containers use them.", Tone: ToneError},
	{Long: "force", Verbs: dockerPruneVerbs, Text: "Skips docker's own prompt: this approval is the only check.", Tone: ToneError},
	{Long: "volumes", Verbs: []string{"rm"}, Text: "Also deletes the container's anonymous volumes.", Tone: ToneError},
	{Long: "all", Verbs: dockerPruneVerbs, Text: "Also removes every unused image, not only dangling ones.", Tone: ToneError},
	{Long: "env", Text: "Visible to anyone who can `docker inspect` it."},
	{Long: "no-cache", Text: "Rebuilds every layer."},
}

var dockerOutsideNotes = []FlagNote{
	{Long: "privileged", Text: "Full device and kernel access: the container can take over the host.", Tone: ToneError},
	{Long: "network", Value: rx(`^host$`), Text: "Shares the host's network stack.", Tone: ToneError},
	{Long: "pid", Value: rx(`^host$`), Text: "Sees and can signal every host process.", Tone: ToneError},
	{Long: "entrypoint", Text: "Replaces the image's start command.", Tone: ToneWarn},
}

var ghNotes = []FlagNote{
	{Long: "squash", Text: "All commits become one commit on the base branch."},
	{Long: "rebase", Text: "Commits are replayed on the base branch; new SHAs."},
	{Long: "merge", Verbs: []string{"pr merge"}, Text: "Merge commit on the base branch."},
	{Long: "delete-branch", Text: "Deletes the head branch after the merge.", Tone: ToneWarn},
	{Long: "auto", Text: "Merges later, once checks pass, without asking again.", Tone: ToneWarn},
	{Long: "yes", Text: "Skips gh's own prompt.", Tone: ToneWarn},
	{Long: "paginate", Text: "Fetches every page: one request per page."},
	{Long: "method", Value: rx(`^DELETE$`), Text: "Sends a DELETE.", Tone: ToneError},
}

var ghOutsideNotes = []FlagNote{
	{Long: "admin", Text: "Bypasses branch protection.", Tone: ToneError},
}

var curlNotes = []FlagNote{
	{Long: "location", Text: "Follows redirects; each hop is checked against the rules."},
}

// gitNotes name flags by canonical name (the first spelling of its table entry, dashes stripped).
var gitNotes = []FlagNote{
	{Long: "force", Verbs: []string{"worktree remove"}, Text: "Discards uncommitted changes in that worktree.", Tone: ToneError},
	{Long: "force", Verbs: []string{"clean"}, Text: "Deletes untracked files; git cannot restore them.", Tone: ToneError},
	{Long: "x", Verbs: []string{"clean"}, Text: "Also deletes ignored files (build output, .env).", Tone: ToneError},
	{Long: "d", Verbs: []string{"clean"}, Text: "Also deletes untracked directories.", Tone: ToneWarn},
	{Long: "D", Verbs: []string{"branch"}, Text: "Deletes the branch even when it is not merged.", Tone: ToneError},
	{Long: "delete", Verbs: []string{"push"}, Text: "Deletes the remote branch.", Tone: ToneError},
	{Long: "squash", Verbs: []string{"merge"}, Text: "Stages the merge as one change; no merge commit."},
	{Long: "no-ff", Text: "Always creates a merge commit."},
	{Long: "set-upstream", Verbs: []string{"push"}, Text: "Sets the upstream of the local branch."},
}

var gitOutsideNotes = []FlagNote{
	{Long: "force", Short: "f", Verbs: []string{"push"}, Text: "Overwrites remote history.", Tone: ToneError},
}

// gitRoles maps a git flag's canonical name to its role; others read as behaviour.
var gitRoles = map[string]Role{
	"dir":   RoleTarget,
	"quiet": RoleOutput, "verbose": RoleOutput, "stat": RoleOutput, "patch": RoleOutput,
	"porcelain": RoleOutput, "name-only": RoleOutput,
}
