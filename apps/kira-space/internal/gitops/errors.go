package gitops

import "strings"

// classifyRule is one ClassifyOpError row: a test over lower-cased stderr plus its kind; rows never
// widen gitclient.ErrorKind.
type classifyRule struct {
	match func(lower string) bool
	kind  string
}

// hasConflictLine is the line-anchored conflict check, run before every row: a commit subject like
// "Handle connection refused" would otherwise trip NetworkFailed.
func hasConflictLine(lower string) bool {
	for _, line := range strings.Split(lower, "\n") {
		line = strings.TrimSpace(line)
		if strings.HasPrefix(line, "error: could not apply ") ||
			strings.HasPrefix(line, "error: could not revert ") ||
			strings.HasPrefix(line, "conflict (") {
			return true
		}
	}
	return false
}

// classifyOpErrorRules is ClassifyOpError's ordered table: a specific rule must precede the general
// one that would swallow it.
var classifyOpErrorRules = []classifyRule{
	// Checked first; see hasConflictLine.
	{kind: "Conflict", match: hasConflictLine},

	// Prepended in this order: "not found" would swallow RemoteNotFound, a broad "! [rejected]" the
	// lease kinds.
	{kind: "HookRejected", match: func(lower string) bool { return strings.Contains(lower, "hook declined") }},
	{kind: "LeaseViolation", match: func(lower string) bool { return strings.Contains(lower, "(stale info)") }},
	{kind: "RemoteRefUpdated", match: func(lower string) bool {
		return strings.Contains(lower, "(remote ref updated since checkout)")
	}},
	{kind: "NonFastForward", match: func(lower string) bool {
		// The last pattern is `merge --ff-only`'s message on a diverged branch (git 2.43), from
		// pull's integrate phase.
		return strings.Contains(lower, "! [rejected]") || strings.Contains(lower, "non-fast-forward") ||
			strings.Contains(lower, "fetch first") || strings.Contains(lower, "not possible to fast-forward")
	}},
	{kind: "AuthFailed", match: func(lower string) bool {
		return strings.Contains(lower, "terminal prompts disabled") || strings.Contains(lower, "could not read username") ||
			strings.Contains(lower, "could not read password") || strings.Contains(lower, "authentication failed for") ||
			strings.Contains(lower, "unable to read askpass response")
	}},
	{kind: "NetworkFailed", match: func(lower string) bool {
		return strings.Contains(lower, "could not resolve host") || strings.Contains(lower, "connection refused") ||
			strings.Contains(lower, "connection timed out") || strings.Contains(lower, "unable to access '")
	}},
	{kind: "RemoteNotFound", match: func(lower string) bool {
		return strings.Contains(lower, "does not appear to be a git repository") || strings.Contains(lower, "repository not found")
	}},
	{kind: "RemoteRefMissing", match: func(lower string) bool {
		return strings.Contains(lower, "remote ref does not exist") || strings.Contains(lower, "unable to delete '")
	}},

	{kind: "AlreadyExists", match: func(lower string) bool {
		// "a branch named '…' already exists" / "tag '…' already exists".
		return strings.Contains(lower, "already exists")
	}},
	{kind: "NotFullyMerged", match: func(lower string) bool { return strings.Contains(lower, "is not fully merged") }},
	{kind: "WorktreeConflict", match: func(lower string) bool {
		// Covers the switch refusal and the delete refusal for a branch used by a worktree.
		return strings.Contains(lower, "used by worktree at")
	}},
	{kind: "StashIndexConflict", match: func(lower string) bool {
		// `apply --index` or `pop --index` onto an already-conflicted index.
		return strings.Contains(lower, "conflicts in index")
	}},
	{kind: "UntrackedWouldBeOverwritten", match: func(lower string) bool {
		// Matches both the plural list header and --discard-changes' singular form.
		return strings.Contains(lower, "untracked working tree file")
	}},
	{kind: "DirtyWorktree", match: func(lower string) bool {
		return strings.Contains(lower, "local changes to the following files would be overwritten")
	}},
	{kind: "DirtyWorktree", match: func(lower string) bool {
		// `git rebase --onto` refuses a dirty tree with these two strings; same remedy as
		// DirtyWorktree.
		return strings.Contains(lower, "cannot rebase: you have unstaged changes") ||
			strings.Contains(lower, "cannot rebase: your index contains uncommitted changes")
	}},
	{kind: "DirtyWorktree", match: func(lower string) bool {
		// `worktree remove` on a dirty worktree.
		return strings.Contains(lower, "contains modified or untracked files")
	}},
	{kind: "WorktreeLocked", match: func(lower string) bool {
		// `worktree remove` on a locked tree; own kind, since LockHeld means retry and this means
		// unlock the worktree first.
		return strings.Contains(lower, "locked working tree")
	}},
	{kind: "OperationInProgress", match: func(lower string) bool {
		return strings.Contains(lower, "cannot switch branch while") ||
			(strings.Contains(lower, "there is no") && strings.Contains(lower, "in progress"))
	}},
	{kind: "Conflict", match: func(lower string) bool {
		return strings.Contains(lower, "could not apply") || strings.Contains(lower, "could not revert") || strings.Contains(lower, "conflict (")
	}},
	{kind: "NotFound", match: func(lower string) bool {
		return strings.Contains(lower, "reference is not a tree:") || strings.Contains(lower, "no branch named") ||
			strings.Contains(lower, "not found") || strings.Contains(lower, "bad object") || strings.Contains(lower, "invalid reference")
	}},
	{kind: "NotFound", match: func(lower string) bool {
		// `git rebase --onto` with a nonexistent <branch>.
		return strings.Contains(lower, "no such branch/commit")
	}},
	{kind: "LockHeld", match: func(lower string) bool {
		return strings.Contains(lower, "index.lock") || strings.Contains(lower, "another git process seems to be running")
	}},
}

// withoutPathListLines drops tab-indented lines, where git lists paths a pattern could match.
func withoutPathListLines(stderr string) string {
	lines := strings.Split(stderr, "\n")
	kept := lines[:0]
	for _, line := range lines {
		if !strings.HasPrefix(line, "\t") {
			kept = append(kept, line)
		}
	}
	return strings.Join(kept, "\n")
}

func ClassifyOpError(stderr string, exitCode int) (kind, message string) {
	_ = exitCode // reserved for a future row that needs it; no row in this table does yet.
	lower := strings.ToLower(withoutPathListLines(stderr))
	message = strings.TrimSpace(stderr)

	for _, rule := range classifyOpErrorRules {
		if rule.match(lower) {
			return rule.kind, message
		}
	}
	return "Unknown", message
}

// ClassifyRemoteError matches porcelainReason ("" for fetch) first, then falls through to
// ClassifyOpError.
func ClassifyRemoteError(porcelainReason, stderr string, exitCode int) (kind, message string) {
	lower := strings.ToLower(porcelainReason)
	switch {
	case strings.Contains(lower, "hook declined"):
		return "HookRejected", strings.TrimSpace(stderr)
	case strings.Contains(lower, "stale info"):
		return "LeaseViolation", strings.TrimSpace(stderr)
	case strings.Contains(lower, "remote ref updated since checkout"):
		return "RemoteRefUpdated", strings.TrimSpace(stderr)
	case strings.Contains(lower, "fetch first") || strings.Contains(lower, "non-fast-forward"):
		return "NonFastForward", strings.TrimSpace(stderr)
	}
	return ClassifyOpError(stderr, exitCode)
}

// ExtractRemoteMessage returns every stderr line starting "remote: ", prefix stripped and
// right-trimmed, joined with "\n".
func ExtractRemoteMessage(stderr string) string {
	var lines []string
	for _, line := range strings.Split(stderr, "\n") {
		if rest, ok := strings.CutPrefix(line, "remote: "); ok {
			lines = append(lines, strings.TrimRight(rest, " "))
		}
	}
	return strings.Join(lines, "\n")
}
