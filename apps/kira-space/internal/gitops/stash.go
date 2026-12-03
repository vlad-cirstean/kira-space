package gitops

import "strconv"

// StashPushArgs builds `stash push [-u] [-k] [-m <message>] [-- <paths...>]`; each path gets
// `:(literal)` magic, repo-relative, never NFC-normalized.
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

// AutoStashMessagePrefix prefixes every auto-stash message (git then adds "On <originBranch>: ").
const AutoStashMessagePrefix = "auto-stash: "

// AutoStashMessage builds "auto-stash: switching to <target>", never with a newline: stash-list
// readers depend on one reflog-subject line.
func AutoStashMessage(target string) string {
	return AutoStashMessagePrefix + "switching to " + target
}

// StashApplyArgs builds `stash apply [--index] <sha>`; apply accepts a raw sha.
func StashApplyArgs(sha string, restoreIndex bool) []string {
	args := []string{"stash", "apply"}
	if restoreIndex {
		args = append(args, "--index")
	}
	return append(args, sha)
}

// StashPopArgs builds `stash pop [--index] stash@{<index>}`: pop refuses a raw sha, so the caller
// verifies `rev-parse stash@{index} == sha` first.
func StashPopArgs(index int, restoreIndex bool) []string {
	args := []string{"stash", "pop"}
	if restoreIndex {
		args = append(args, "--index")
	}
	return append(args, stashRef(index))
}

// StashDropArgs builds `stash drop stash@{<index>}`, addressed like pop.
func StashDropArgs(index int) []string {
	return []string{"stash", "drop", stashRef(index)}
}

// StashBranchArgs builds `stash branch <name> stash@{<index>}`: a raw sha applies but never drops,
// so it addresses by position.
func StashBranchArgs(name string, index int) []string {
	return []string{"stash", "branch", name, stashRef(index)}
}

// StashRevParseArgs is the sha-verification spawn (`rev-parse stash@{<index>}`) that pop, drop and
// branch run just before writing.
func StashRevParseArgs(index int) []string {
	return []string{"rev-parse", stashRef(index)}
}

func stashRef(index int) string {
	return "stash@{" + strconv.Itoa(index) + "}"
}
