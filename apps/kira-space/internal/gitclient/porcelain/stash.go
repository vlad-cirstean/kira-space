package porcelain

import (
	"bytes"
	"fmt"
	"strconv"
	"strings"
)

// StashFormat: %gd (read as Index), %H, %P (base, index, untracked sha), %at, %gs last: git keeps a
// literal 0x1f from the HEAD subject.
const StashFormat = "%gd%x1f%H%x1f%P%x1f%at%x1f%gs"

const stashFormatFieldCount = 5

func StashListArgs() []string {
	return []string{"stash", "list", "-z", "--numstat", "-M", "-C", "--format=" + StashFormat}
}

// StashBaseSubjectArgs builds one batch `log --no-walk` resolving every baseSha's subject: %gs
// names only the stash commit's.
func StashBaseSubjectArgs(shas []string) []string {
	args := make([]string, 0, 5+len(shas))
	args = append(args, "log", "--no-walk", "--format=%H%x1f%s", "-z")
	return append(append(args, shas...), "--")
}

// StashUntrackedLsTreeArgs builds `ls-tree -r --name-only -z <untrackedSha>`; each path becomes a
// FileAdded (no "before").
func StashUntrackedLsTreeArgs(sha string) []string {
	return []string{"ls-tree", "-r", "--name-only", "-z", sha}
}

// StashEntry mirrors @kira/git-ipc's StashEntry: UntrackedSha omitempty, Branch present as null.
type StashEntry struct {
	Index             int     `json:"index"`
	Sha               string  `json:"sha"`
	BaseSha           string  `json:"baseSha"`
	BaseSubject       string  `json:"baseSubject"`
	IndexSha          string  `json:"indexSha"`
	UntrackedSha      *string `json:"untrackedSha,omitempty"`
	Message           string  `json:"message"`
	Branch            *string `json:"branch"`
	Timestamp         int64   `json:"timestamp"`
	FileCount         int     `json:"fileCount"`
	IncludedUntracked bool    `json:"includedUntracked"`
}

// parseBranchFromMessage parses the "WIP on <b>: " or "On <b>: " reflog prefix; nil for a detached
// stash. %gs, not %s, survives `stash store`.
func parseBranchFromMessage(message string) *string {
	for _, prefix := range []string{"WIP on ", "On "} {
		rest, ok := strings.CutPrefix(message, prefix)
		if !ok {
			continue
		}
		idx := strings.Index(rest, ": ")
		if idx < 0 {
			continue
		}
		branch := rest[:idx]
		if branch == "(no branch)" {
			return nil
		}
		return &branch
	}
	return nil
}

func parseStashIndex(gd string) (int, error) {
	if !strings.HasPrefix(gd, "stash@{") || !strings.HasSuffix(gd, "}") {
		return 0, fmt.Errorf("porcelain: stash list: malformed reflog selector %q", gd)
	}
	n := gd[len("stash@{") : len(gd)-1]
	idx, err := strconv.Atoi(n)
	if err != nil {
		return 0, fmt.Errorf("porcelain: stash list: reflog selector %q: %w", gd, err)
	}
	return idx, nil
}

func isStackStashHeader(rec []byte) bool {
	return bytes.HasPrefix(rec, []byte("stash@{"))
}

// isRenameNumstatRecord reports a rename header (empty path), so the next two records are
// originalPath and path.
func isRenameNumstatRecord(rec []byte, first bool) bool {
	if first {
		rec = bytes.TrimPrefix(rec, []byte("\n"))
	}
	fields := SplitLimitedFields(rec, '\t', 3)
	return len(fields) == 3 && len(fields[2]) == 0
}

// collectNumstatRecs gathers one header's numstat records; rename paths are consumed by position,
// so a file named "stash@{0}" is no header.
func collectNumstatRecs(recs [][]byte, i int) ([][]byte, int) {
	var numstatRecs [][]byte
	for i < len(recs) {
		rec := recs[i]
		if isRenameNumstatRecord(rec, len(numstatRecs) == 0) {
			if i+2 >= len(recs) {
				break // let ParseNumstatRecords report the truncated-rename error below.
			}
			numstatRecs = append(numstatRecs, rec, recs[i+1], recs[i+2])
			i += 3
			continue
		}
		if isStackStashHeader(rec) {
			break
		}
		numstatRecs = append(numstatRecs, rec)
		i++
	}
	return numstatRecs, i
}

// parseStashRecords walks the records; subjects maps baseSha to baseSubject, a missing entry giving
// "".
func parseStashRecords(recs [][]byte, subjects map[string]string) ([]StashEntry, error) {
	var out []StashEntry
	i := 0
	for i < len(recs) {
		header := recs[i]
		if !isStackStashHeader(header) {
			return nil, fmt.Errorf("porcelain: stash list: record %d is not a header: %q", i, header)
		}
		fields := SplitLimitedFields(header, fieldDelim, stashFormatFieldCount)
		if len(fields) != stashFormatFieldCount {
			return nil, fmt.Errorf("porcelain: stash list: header record has %d fields, want %d", len(fields), stashFormatFieldCount)
		}
		index, err := parseStashIndex(string(fields[0]))
		if err != nil {
			return nil, err
		}
		sha := string(fields[1])
		parents := parseParents(fields[2])
		if len(parents) < 1 {
			return nil, fmt.Errorf("porcelain: stash list: entry %s has no parents", sha)
		}
		timestamp, err := parseUnixSeconds(fields[3])
		if err != nil {
			return nil, fmt.Errorf("porcelain: stash list: entry %s: timestamp: %w", sha, err)
		}
		message := string(fields[4])

		var indexSha string
		var untrackedSha *string
		if len(parents) > 1 {
			indexSha = parents[1]
		}
		if len(parents) > 2 {
			u := parents[2]
			untrackedSha = &u
		}

		i++
		numstatRecs, resumeAt := collectNumstatRecs(recs, i)
		i = resumeAt
		if len(numstatRecs) > 0 {
			numstatRecs[0] = bytes.TrimPrefix(numstatRecs[0], []byte("\n"))
		}
		numstat, err := ParseNumstatRecords(numstatRecs)
		if err != nil {
			return nil, fmt.Errorf("porcelain: stash list: entry %s: %w", sha, err)
		}

		out = append(out, StashEntry{
			Index: index, Sha: sha, BaseSha: parents[0], BaseSubject: subjects[parents[0]],
			IndexSha: indexSha, UntrackedSha: untrackedSha, Message: message,
			Branch: parseBranchFromMessage(message), Timestamp: timestamp,
			FileCount: len(numstat), IncludedUntracked: untrackedSha != nil,
		})
	}
	return out, nil
}

// ParseStashList parses -z output: each header takes zero or more numstat records; the first has a
// leading "\n" (log-shaped).
func ParseStashList(raw []byte, subjects map[string]string) ([]StashEntry, error) {
	splitter := NewRecordSplitter(0)
	recs, err := splitter.Push(raw)
	if err != nil {
		return nil, err
	}
	if flushed := splitter.Flush(); flushed != nil {
		return nil, fmt.Errorf("porcelain: stash list: unterminated trailing bytes: %q", flushed)
	}
	return parseStashRecords(recs, subjects)
}

func ParseStashBaseSubjects(raw []byte) (map[string]string, error) {
	splitter := NewRecordSplitter(0)
	recs, err := splitter.Push(raw)
	if err != nil {
		return nil, err
	}
	if flushed := splitter.Flush(); flushed != nil {
		return nil, fmt.Errorf("porcelain: stash base subjects: unterminated trailing bytes: %q", flushed)
	}
	out := make(map[string]string, len(recs))
	for _, rec := range recs {
		fields := SplitLimitedFields(rec, fieldDelim, 2)
		if len(fields) != 2 {
			return nil, fmt.Errorf("porcelain: stash base subjects: record %q has %d fields, want 2", rec, len(fields))
		}
		out[string(fields[0])] = string(fields[1])
	}
	return out, nil
}
