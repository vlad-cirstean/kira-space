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
	{Long: "delete", Verbs: []string{"push"}, Text: "Removes the branch on the remote.", Tone: ToneError},
	{Long: "force-with-lease", Verbs: []string{"push"}, Text: "Overwrites remote history unless the remote moved since your last fetch.", Tone: ToneError},
	{Long: "set-upstream", Verbs: []string{"push"}, Text: "The local branch tracks the pushed one."},
	{Long: "force", Verbs: []string{"push"}, Text: "Overwrites remote history.", Tone: ToneError},
	{Long: "mirror", Verbs: []string{"push"}, Text: "Overwrites or deletes branches on the remote.", Tone: ToneError},
	{Long: "all", Verbs: []string{"push"}, Text: "Overwrites or deletes branches on the remote.", Tone: ToneError},
	{Long: "prune", Verbs: []string{"push"}, Text: "Overwrites or deletes branches on the remote.", Tone: ToneError},
}

var gitOutsideNotes = []FlagNote{
	{Long: "force", Short: "f", Verbs: []string{"push"}, Text: "Overwrites remote history.", Tone: ToneError},
}

// gitRanks maps a git flag's canonical name, or `verb:canon` for one verb, to its card band; every
// canon of gitVerbFlags needs one (TestFieldLabels).
var gitRanks = map[string]Rank{
	"all": RankTarget, "tags": RankTarget, "heads": RankTarget,
	"ff-only": RankInput, "force-with-lease": RankEffect, "delete": RankEffect, "force": RankEffect,
	"prune": RankMisc, "set-upstream": RankMisc, "remote:v": RankOutput,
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
	flags := gitVerbFlags[key]
	if i := slices.IndexFunc(flags, func(g gitFlag) bool { return g.canon == canon }); i >= 0 {
		return i
	}
	return len(flags)
}
