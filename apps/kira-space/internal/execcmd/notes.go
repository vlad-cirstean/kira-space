package execcmd

import (
	"regexp"
	"slices"
)

// Consequence notes shown beside flags on the approval card. English.

func rx(s string) *regexp.Regexp { return regexp.MustCompile(s) }

var kubectlNotes = []FlagNote{
	{Long: "all-namespaces", Text: "Every namespace the context can reach, not one.", Tone: ToneWarn},
	{Long: "dry-run", Text: "Nothing is changed.", Tone: ToneOK},
	{Long: "replicas", Value: rx(`^0$`), Text: "Scales to zero: every pod of it stops.", Tone: ToneError},
}

var kubectlOutsideNotes = []FlagNote{
	{Long: "grace-period", Value: rx(`^0$`), Text: "Pods are killed at once: no graceful shutdown.", Tone: ToneError},
	{Long: "force", Text: "Does not wait for the kubelet; the pod may keep running on its node.", Tone: ToneError},
	{Long: "all", Verbs: []string{"delete"}, Text: "Deletes every object of that kind in the namespace.", Tone: ToneError},
}

var dockerPruneVerbs = []string{"system prune", "image prune", "volume prune", "network prune"}

var dockerNotes = []FlagNote{
	{Long: "rm", Text: "Its filesystem is lost when it stops.", Tone: ToneWarn},
	{Long: "volume", Value: rx(`:ro$`), Tone: ToneOK},
	{Long: "volume", Text: "The container can change these host files.", Tone: ToneWarn},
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
	{Long: "delete-branch", Text: "Removes the head branch once merged.", Tone: ToneWarn},
	{Long: "auto", Text: "Merges later, once checks pass, without asking again.", Tone: ToneWarn},
	{Long: "yes", Text: "This approval is the only check.", Tone: ToneWarn},
	{Long: "paginate", Text: "Fetches every page: one request per page."},
	{Long: "method", Value: rx(`^DELETE$`), Tone: ToneError},
}

var ghOutsideNotes = []FlagNote{
	{Long: "admin", Text: "Bypasses branch protection.", Tone: ToneError},
}

var curlNotes = []FlagNote{
	{Long: "location", Text: "Each hop is checked against the rules."},
}

// gitNotes name flags by canonical name (first spelling of the table entry, dashes stripped).
var gitNotes = []FlagNote{
	{Long: "force", Verbs: []string{"worktree remove"}, Text: "Discards uncommitted changes in that worktree.", Tone: ToneError},
	{Long: "force", Verbs: []string{"clean"}, Text: "Deletes untracked files; git cannot restore them.", Tone: ToneError},
	{Long: "x", Verbs: []string{"clean"}, Text: "Also deletes what .gitignore hides (build output, .env).", Tone: ToneError},
	{Long: "d", Verbs: []string{"clean"}, Text: "Also deletes untracked folders.", Tone: ToneWarn},
	{Long: "D", Verbs: []string{"branch"}, Text: "Deletes the branch even when it is not merged.", Tone: ToneError},
	{Long: "delete", Verbs: []string{"push"}, Text: "Removes the branch on the remote.", Tone: ToneError},
	{Long: "squash", Verbs: []string{"merge"}, Text: "Stages the merge as one change; no merge commit."},
	{Long: "no-ff", Text: "Even when a fast-forward is possible."},
	{Long: "set-upstream", Verbs: []string{"push"}, Text: "The local branch tracks the pushed one."},
}

var gitOutsideNotes = []FlagNote{
	{Long: "force", Short: "f", Verbs: []string{"push"}, Text: "Overwrites remote history.", Tone: ToneError},
}

// gitRanks maps a git flag's canonical name, or `verb:canon` for one verb, to its card band; every
// canon of gitVerbFlags needs one (TestFieldLabels).
var gitRanks = map[string]Rank{
	"all": RankTarget, "update": RankTarget, "remotes": RankTarget, "no-merged": RankTarget, "contains": RankTarget,
	"merged": RankTarget, "first-parent": RankTarget, "since": RankTarget, "author": RankTarget, "grep": RankTarget,
	"cached": RankTarget, "staged": RankTarget, "modified": RankTarget, "others": RankTarget,
	"exclude-standard": RankTarget, "r": RankTarget, "tags": RankTarget, "L": RankTarget,
	"include-untracked": RankTarget,
	"message":           RankInput, "e": RankInput, "source": RankInput, "create": RankInput, "b": RankInput, "move": RankInput,
	"set-upstream-to": RankInput, "unset-upstream": RankInput, "list": RankInput, "abort": RankInput,
	"continue": RankInput, "skip": RankInput, "onto": RankInput, "autostash": RankMisc, "no-ff": RankInput, "squash": RankInput, "ff-only": RankInput,
	"force": RankEffect, "D": RankEffect, "delete": RankEffect, "x": RankEffect, "d": RankEffect, "dry-run": RankEffect,
	"short": RankOutput, "branch": RankOutput, "porcelain": RankOutput, "stat": RankOutput, "name-only": RankOutput,
	"word-diff": RankOutput, "unified": RankOutput, "oneline": RankOutput, "patch": RankOutput, "graph": RankOutput,
	"max-count": RankOutput, "format": RankOutput, "line-number": RankOutput, "files-with-matches": RankOutput,
	"abbrev-ref": RankOutput, "show-toplevel": RankOutput, "count": RankOutput, "summary": RankOutput,
	"numbered": RankOutput, "verbose": RankOutput, "show-current": RankOutput,
	"ignore-case": RankMisc, "word-regexp": RankMisc, "always": RankMisc, "annotate": RankMisc, "no-edit": RankMisc,
	"prune": RankMisc, "set-upstream": RankMisc, "rm:cached": RankMisc, "remote:v": RankOutput,
}

// gitRank is the band of a git flag: the `verb:canon` entry, else the canon's.
func gitRank(key, canon string) Rank {
	if r, ok := gitRanks[key+":"+canon]; ok {
		return r
	}
	return gitRanks[canon]
}

// gitOrder is the flag's position in its verb's table: the order inside a band.
func gitOrder(key, canon string) int {
	groups := gitVerbFlags[key].groups
	if i := slices.IndexFunc(groups, func(g gitGroup) bool { return g.canon == canon }); i >= 0 {
		return i
	}
	return len(groups)
}
