package porcelain

import (
	"fmt"
	"strconv"
	"strings"
)

// MergeTreeArgs builds `merge-tree --write-tree --messages --name-only -z [--merge-base=<sha>]
// <base> <other>`; revert prediction supplies a merge base.
func MergeTreeArgs(base, other, mergeBase string) []string {
	args := []string{"merge-tree", "--write-tree", "--messages", "--name-only", "-z"}
	if mergeBase != "" {
		args = append(args, "--merge-base="+mergeBase)
	}
	return append(args, base, other)
}

// MergePrediction is merge-tree's outcome: "clean" (TreeID/Messages) or "conflicts"
// (Paths/Messages); exit 0 and 1 are real outcomes, above 1 a spawn failure.
type MergePrediction struct {
	Kind     string
	TreeID   string
	Paths    []string
	Messages []string
}

// splitNULTerminated splits raw on NUL, dropping the empty trailing entry.
func splitNULTerminated(raw []byte) []string {
	parts := strings.Split(string(raw), "\x00")
	if len(parts) > 0 && parts[len(parts)-1] == "" {
		parts = parts[:len(parts)-1]
	}
	return parts
}

// ParseMergeTreeOutput parses -z stdout for exit 0 or 1 only.
func ParseMergeTreeOutput(stdout []byte, exitCode int) (MergePrediction, error) {
	if exitCode != 0 && exitCode != 1 {
		return MergePrediction{}, fmt.Errorf("porcelain: merge-tree exited %d, not a clean/conflict result", exitCode)
	}
	fields := splitNULTerminated(stdout)
	if len(fields) == 0 {
		return MergePrediction{}, fmt.Errorf("porcelain: merge-tree produced no output")
	}
	treeID := fields[0]
	rest := fields[1:]

	var paths []string
	for len(rest) > 0 {
		if rest[0] == "" {
			rest = rest[1:]
			break
		}
		paths = append(paths, rest[0])
		rest = rest[1:]
	}
	if len(paths) > 0 && len(rest) == 0 {
		// The paths list never reached its empty terminator: malformed or truncated stream.
		return MergePrediction{}, fmt.Errorf("porcelain: merge-tree path list never reached its terminator")
	}

	var messages []string
	for len(rest) > 0 {
		n, err := strconv.Atoi(rest[0])
		if err != nil || n < 0 {
			return MergePrediction{}, fmt.Errorf("porcelain: merge-tree message record has an invalid path count %q", rest[0])
		}
		need := 1 + n + 2
		if len(rest) < need {
			return MergePrediction{}, fmt.Errorf("porcelain: merge-tree message record truncated (wanted %d fields, got %d)", need, len(rest))
		}
		messages = append(messages, rest[1+n+1])
		rest = rest[need:]
	}

	if exitCode == 0 {
		return MergePrediction{Kind: "clean", TreeID: treeID, Messages: messages}, nil
	}
	return MergePrediction{Kind: "conflicts", Paths: paths, Messages: messages}, nil
}
