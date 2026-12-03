package gitops

import (
	"bufio"
	"bytes"
	"fmt"
	"strings"
)

// PushArgs builds a --porcelain push of refs/heads/<local>:refs/heads/<remote-side>; names stay
// separate for differently named upstreams.
func PushArgs(remote, localBranch, remoteBranch string, setUpstream bool) []string {
	argv := []string{"push", "--porcelain", "--progress"}
	if setUpstream {
		argv = append(argv, "--set-upstream")
	}
	return append(argv, remote, branchRefspec(localBranch, remoteBranch))
}

// ForcePushArgs builds bare --force-with-lease --force-if-includes (--force when plain); gitsession
// compares the re-read remote tip with expectedRemoteTip.
func ForcePushArgs(remote, localBranch, remoteBranch string, plain bool) []string {
	argv := []string{"push", "--porcelain", "--progress"}
	if plain {
		argv = append(argv, "--force")
	} else {
		argv = append(argv, "--force-with-lease", "--force-if-includes")
	}
	return append(argv, remote, branchRefspec(localBranch, remoteBranch))
}

// DeleteRemoteBranchArgs builds `git push --porcelain --progress <remote> --delete
// refs/heads/<branch>`; the full ref avoids a same-named tag.
func DeleteRemoteBranchArgs(remote, branch string) []string {
	return []string{"push", "--porcelain", "--progress", remote, "--delete", "refs/heads/" + branch}
}

func branchRefspec(localBranch, remoteBranch string) string {
	return "refs/heads/" + localBranch + ":refs/heads/" + remoteBranch
}

// PushStatus is one --porcelain line: `<flag>\t<src>:<dst>\t<summary>`.
type PushStatus struct {
	// Flag is ' ' (fast-forward), '+' (forced), '*' (new), '-' (deleted), '!' (rejected) or '='
	// (up to date).
	Flag byte
	Src  string
	Dst  string
	// Summary is `<from>..<to>`, `<from>...<to> (forced update)`, `[new branch]`, `[deleted]` or
	// `[rejected] (<reason>)`.
	Summary string
	// Reason is the parenthesised text ending Summary, "" when none.
	Reason string
}

// ParsePushPorcelain parses `git push --porcelain` stdout; empty input (`--delete` of a missing
// ref) is zero statuses, not an error.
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
			// --set-upstream adds a human-readable aside here, not a ref outcome: skipped, not an
			// error.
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

// extractParenthesised returns the text inside a trailing "(...)", or "" when absent.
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

// fromTo parses "<from>..<to>" or "<from>...<to> (forced update)", stripping a "(...)" suffix
// first.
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

// PushUpdates derives RefUpdate[] from a parsed block; rejected ('!') and up-to-date ('=') lines
// add no entry.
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
		// '!' and '=': nothing moved.
	}
	return out
}
