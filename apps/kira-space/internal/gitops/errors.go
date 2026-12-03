package gitops

import "strings"

// classifyRule is one ClassifyOpError row: a test over lower-cased stderr plus its kind. Rows never widen gitclient.ErrorKind;
// a classified failure is an OpResult{ok:false, error:{kind,message}}, not an RPC error.
type classifyRule struct {
	match func(lower string) bool
	kind  string
}

// hasConflictLine is the line-anchored conflict check, run before every table row. A commit subject or file path is user text in the
// same stderr blob every row scans with strings.Contains (a commit titled "Handle connection refused" tripped NetworkFailed).
// Anchoring on line start avoids it: no user text sits at the start of a line where git writes these markers.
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

// classifyOpErrorRules is ClassifyOpError's ordered table: a slice, not a map, because a specific rule must precede the general one it would be swallowed by.
var classifyOpErrorRules = []classifyRule{
	// Checked first; see hasConflictLine.
	{kind: "Conflict", match: hasConflictLine},

	// Prepended in this order: "not found" would swallow RemoteNotFound and a broad "! [rejected]" the two lease kinds.
	{kind: "HookRejected", match: func(lower string) bool { return strings.Contains(lower, "hook declined") }},
	{kind: "LeaseViolation", match: func(lower string) bool { return strings.Contains(lower, "(stale info)") }},
	{kind: "RemoteRefUpdated", match: func(lower string) bool {
		return strings.Contains(lower, "(remote ref updated since checkout)")
	}},
	{kind: "NonFastForward", match: func(lower string) bool {
		// The last pattern is `merge --ff-only`'s message on a diverged branch (git 2.43): "fatal: Not possible to fast-forward, aborting."
		// It comes from pull's integrate phase, not a push, so no porcelain reason precedes it.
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
		// Covers the switch refusal ("'x' is already used by worktree at") and the delete refusal ("cannot delete branch 'x' used by worktree at").
		return strings.Contains(lower, "used by worktree at")
	}},
	{kind: "StashIndexConflict", match: func(lower string) bool {
		// `apply --index` or `pop --index` onto an already-conflicted index: "error: conflicts in index".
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
		// `git rebase --onto` refuses a dirty tree with these two stderr strings (G26 probe); reuses DirtyWorktree, same remedy.
		return strings.Contains(lower, "cannot rebase: you have unstaged changes") ||
			strings.Contains(lower, "cannot rebase: your index contains uncommitted changes")
	}},
	{kind: "DirtyWorktree", match: func(lower string) bool {
		// `worktree remove` on a dirty worktree: "fatal: '<path>' contains modified or untracked files, use --force to delete it".
		return strings.Contains(lower, "contains modified or untracked files")
	}},
	{kind: "WorktreeLocked", match: func(lower string) bool {
		// `worktree remove` on a locked worktree (G25 probe M5): "fatal: cannot remove a locked working tree, lock reason: <reason>".
		// A dedicated kind: LockHeld means another git process holds index.lock (wait and retry), this means unlock the worktree first.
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
		// `git rebase --onto <onto> <base> <branch>` with a nonexistent <branch>: "fatal: no such branch/commit '<x>'".
		return strings.Contains(lower, "no such branch/commit")
	}},
	{kind: "LockHeld", match: func(lower string) bool {
		return strings.Contains(lower, "index.lock") || strings.Contains(lower, "another git process seems to be running")
	}},
}

// withoutPathListLines drops tab-indented lines, where git lists affected paths (a path may spell
// any pattern in the table).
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

// ClassifyRemoteError matches porcelainReason (the parenthesised text of a push's first rejected --porcelain line; "" for fetch) first,
// then falls through to ClassifyOpError, whose prepended rows cover cases without a porcelain shape.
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

// ExtractRemoteMessage returns every stderr line beginning "remote: ", prefix stripped and right-trimmed (git pads them), joined with "\n".
func ExtractRemoteMessage(stderr string) string {
	var lines []string
	for _, line := range strings.Split(stderr, "\n") {
		if rest, ok := strings.CutPrefix(line, "remote: "); ok {
			lines = append(lines, strings.TrimRight(rest, " "))
		}
	}
	return strings.Join(lines, "\n")
}
