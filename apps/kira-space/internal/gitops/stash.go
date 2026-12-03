package gitops

import "strconv"

// StashPushArgs builds `stash push [-u] [-k] [-m <message>] [-- <paths...>]`. Each path gets `:(literal)` pathspec magic: `git stash push -- 'x*.txt'` would also stash `xy.txt`.
// Paths are repository-relative and never NFC-normalized.
func StashPushArgs(message *string, includeUntracked, keepIndex bool, paths []string) []string {
	args := []string{"stash", "push"}
	if includeUntracked {
		args = append(args, "-u")
	}
	if keepIndex {
		args = append(args, "-k")
	}
	if message != nil {
		args = append(args, "-m", *message)
	}
	if len(paths) > 0 {
		args = append(args, "--")
		for _, p := range paths {
			args = append(args, ":(literal)"+p)
		}
	}
	return args
}

// AutoStashMessagePrefix is prepended to every auto-stash message (git then adds "On <originBranch>: ").
// The client's stashListModel.ts renders an "auto" badge from the same literal; nothing branches on it.
const AutoStashMessagePrefix = "auto-stash: "

// AutoStashMessage builds "auto-stash: switching to <target>". It never contains a newline (target is a resolved ref, branch or sha), since the message becomes one
// reflog-subject line that every stash-list reader (porcelain.parseBranchFromMessage included) depends on.
func AutoStashMessage(target string) string {
	return AutoStashMessagePrefix + "switching to " + target
}

// StashApplyArgs builds `stash apply [--index] <sha>`; apply accepts a raw sha (probe 8), so no stash@{index} translation is needed.
func StashApplyArgs(sha string, restoreIndex bool) []string {
	args := []string{"stash", "apply"}
	if restoreIndex {
		args = append(args, "--index")
	}
	return append(args, sha)
}

// StashPopArgs builds `stash pop [--index] stash@{<index>}`: pop refuses a raw sha (probe 8), so it addresses by stack position. The caller verifies
// `rev-parse stash@{index} == sha` just before this runs.
func StashPopArgs(index int, restoreIndex bool) []string {
	args := []string{"stash", "pop"}
	if restoreIndex {
		args = append(args, "--index")
	}
	return append(args, stashRef(index))
}

// StashDropArgs builds `stash drop stash@{<index>}` — same addressing rule as pop.
func StashDropArgs(index int) []string {
	return []string{"stash", "drop", stashRef(index)}
}

// StashBranchArgs builds `stash branch <name> stash@{<index>}`: given a raw sha it applies but silently never drops (probe 8), so like pop and drop it addresses by stack position.
func StashBranchArgs(name string, index int) []string {
	return []string{"stash", "branch", name, stashRef(index)}
}

// StashRevParseArgs is the sha-verification spawn (`rev-parse stash@{<index>}`) pop, drop and branch run just before writing (the contract's "verify immediately before writing" rule, contract.ts:603-604).
func StashRevParseArgs(index int) []string {
	return []string{"rev-parse", stashRef(index)}
}

func stashRef(index int) string {
	return "stash@{" + strconv.Itoa(index) + "}"
}
