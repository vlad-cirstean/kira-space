package gitops

import (
	"bufio"
	"bytes"
	"fmt"
	"strings"
)

// PushArgs builds `git push --porcelain --progress [--set-upstream] <remote> refs/heads/<local>:refs/heads/<remote-side>`; --porcelain gives each ref's locale-independent outcome.
// The two branch names are separate so a branch tracking a differently-named upstream pushes there; gitsession's resolveUpstreamRemoteBranch falls back to localBranch on first push.
func PushArgs(remote, localBranch, remoteBranch string, setUpstream bool) []string {
	argv := []string{"push", "--porcelain", "--progress"}
	if setUpstream {
		argv = append(argv, "--set-upstream")
	}
	return append(argv, remote, branchRefspec(localBranch, remoteBranch))
}

// ForcePushArgs builds bare --force-with-lease --force-if-includes (plain --force when plain). No explicit --force-with-lease=<ref>:<sha>: gitsession re-reads the
// remote tip just before spawning and compares it with RemoteOpParams.expectedRemoteTip.
func ForcePushArgs(remote, localBranch, remoteBranch string, plain bool) []string {
	argv := []string{"push", "--porcelain", "--progress"}
	if plain {
		argv = append(argv, "--force")
	} else {
		argv = append(argv, "--force-with-lease", "--force-if-includes")
	}
	return append(argv, remote, branchRefspec(localBranch, remoteBranch))
}

// DeleteRemoteBranchArgs builds `git push --porcelain --progress <remote> --delete refs/heads/<branch>`; the full ref keeps a same-named tag unambiguous.
func DeleteRemoteBranchArgs(remote, branch string) []string {
	return []string{"push", "--porcelain", "--progress", remote, "--delete", "refs/heads/" + branch}
}

func branchRefspec(localBranch, remoteBranch string) string {
	return "refs/heads/" + localBranch + ":refs/heads/" + remoteBranch
}

// PushStatus is one parsed line of --porcelain's own output: `<flag>\t<src>:<dst>\t<summary>`.
type PushStatus struct {
	// Flag is one of ' ' (fast-forward), '+' (forced), '*' (new), '-' (deleted), '!' (rejected),
	// '=' (up to date).
	Flag byte
	Src  string
	Dst  string
	// Summary is `<from>..<to>`, `<from>...<to> (forced update)`, `[new branch]`, `[deleted]`, or
	// `[rejected] (<reason>)`.
	Summary string
	// Reason is the parenthesised text at Summary's end, "" when none.
	Reason string
}

// ParsePushPorcelain parses `git push --porcelain` stdout. Empty input (probe P8: `--delete` of a missing ref) is zero statuses, not an error; the caller reads stderr.
func ParsePushPorcelain(stdout []byte) ([]PushStatus, error) {
	if len(bytes.TrimSpace(stdout)) == 0 {
		return nil, nil
	}
	var out []PushStatus
	scanner := bufio.NewScanner(bytes.NewReader(stdout))
	for scanner.Scan() {
		line := scanner.Text()
		if line == "" || line == "Done" || strings.HasPrefix(line, "To ") {
			continue
		}
		status, ok := parsePushPorcelainLine(line)
		if !ok {
			// --set-upstream injects a human-readable aside into this block ("branch 'x' set up to track 'origin/x'.", no tabs, between the ref line and "Done"):
			// not a ref outcome, so skipped rather than an error.
			continue
		}
		out = append(out, status)
	}
	if err := scanner.Err(); err != nil {
		return nil, fmt.Errorf("gitops: scan push --porcelain output: %w", err)
	}
	return out, nil
}

func parsePushPorcelainLine(line string) (PushStatus, bool) {
	fields := strings.Split(line, "\t")
	if len(fields) != 3 || len(fields[0]) != 1 {
		return PushStatus{}, false
	}
	refspec := fields[1]
	srcDst := strings.SplitN(refspec, ":", 2)
	if len(srcDst) != 2 {
		return PushStatus{}, false
	}
	summary := fields[2]
	return PushStatus{
		Flag: fields[0][0], Src: srcDst[0], Dst: srcDst[1], Summary: summary,
		Reason: extractParenthesised(summary),
	}, true
}

// extractParenthesised returns the text inside a trailing "(...)" in s, or "" when s does not end that way.
func extractParenthesised(s string) string {
	if !strings.HasSuffix(s, ")") {
		return ""
	}
	open := strings.LastIndexByte(s, '(')
	if open == -1 {
		return ""
	}
	return s[open+1 : len(s)-1]
}

// fromTo parses a fast-forward or forced summary's "<from>..<to>" or "<from>...<to> (forced update)" shape, stripping any "(...)" suffix first.
func fromTo(summary string) (from, to *string, ok bool) {
	body := summary
	if idx := strings.Index(body, " ("); idx != -1 {
		body = body[:idx]
	}
	sep := ".."
	if strings.Contains(body, "...") {
		sep = "..."
	}
	parts := strings.SplitN(body, sep, 2)
	if len(parts) != 2 {
		return nil, nil, false
	}
	f, t := parts[0], parts[1]
	return &f, &t, true
}

// PushUpdates derives RefUpdate[] from a parsed --porcelain block, git's machine-readable statement of each ref's outcome.
// A rejected ('!') or up-to-date ('=') line moved nothing and adds no entry.
func PushUpdates(statuses []PushStatus) []RefUpdate {
	var out []RefUpdate
	for _, s := range statuses {
		switch s.Flag {
		case ' ':
			if from, to, ok := fromTo(s.Summary); ok {
				out = append(out, RefUpdate{Ref: s.Dst, From: from, To: to, Forced: false})
			}
		case '+':
			if from, to, ok := fromTo(s.Summary); ok {
				out = append(out, RefUpdate{Ref: s.Dst, From: from, To: to, Forced: true})
			}
		case '*', '-':
			out = append(out, RefUpdate{Ref: s.Dst, From: nil, To: nil, Forced: false})
		}
		// '!' (rejected) and '=' (up to date): nothing moved.
	}
	return out
}
