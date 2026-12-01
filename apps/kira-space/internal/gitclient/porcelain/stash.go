package porcelain

import (
	"bytes"
	"fmt"
	"strconv"
	"strings"
)

// StashFormat is stash.list's own five-field format string: %gd (the stash@{N} reflog
// selector — read back as StashEntry.Index, decoupled from output order, since a stack mutation
// elsewhere can shift it between reads), %H (the stash commit's own sha), %P (every parent,
// space-separated — baseSha first, indexSha second, untrackedSha third iff -u was used, mirroring
// @kira/git-core's model/stash.ts "Parent 1/2/3" doc comments exactly), %at (push time), %gs (the
// REFLOG subject, NOT %s — see StashEntry.Message's own doc comment on why) — %gs is LAST, not
// fourth: git keeps a literal 0x1f inside a hostile default stash message (it embeds the
// HEAD commit's own subject verbatim, e.g. "WIP on main: " + a subject containing 0x1f), which
// would otherwise shift %at into the message and corrupt every field after it — the same reason
// %s sits last in LogFormat.
const StashFormat = "%gd%x1f%H%x1f%P%x1f%at%x1f%gs"

const stashFormatFieldCount = 5

// StashListArgs builds `stash list -z --numstat -M -C --format=<StashFormat>` verbatim
// (contract.ts's own stash.list doc comment).
func StashListArgs() []string {
	return []string{"stash", "list", "-z", "--numstat", "-M", "-C", "--format=" + StashFormat}
}

// StashBaseSubjectArgs builds the batch `log --no-walk --format=%H%x1f%s -z <shas...>` spawn that
// resolves every distinct baseSha's own commit subject in one call — model/stash.ts's own doc
// comment states the mechanism directly: %gs cannot name a PARENT commit's subject, only the stash
// commit's own.
func StashBaseSubjectArgs(shas []string) []string {
	args := make([]string, 0, 5+len(shas))
	args = append(args, "log", "--no-walk", "--format=%H%x1f%s", "-z")
	return append(append(args, shas...), "--")
}

// StashUntrackedLsTreeArgs builds `ls-tree -r --name-only -z <untrackedSha>` — the untracked
// helper commit's own tree, each path folded into stash.show's FileChange list as FileAdded
// (untracked content by definition has no "before", contract.ts's own stash.show doc comment).
func StashUntrackedLsTreeArgs(sha string) []string {
	return []string{"ls-tree", "-r", "--name-only", "-z", sha}
}

// StashEntry mirrors @kira/git-ipc's own StashEntry field for field:
// UntrackedSha is `string | undefined` (omitempty), Branch is `string | null` (present, no
// omitempty).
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

// parseBranchFromMessage parses model/stash.ts's own "WIP on <b>: "/"On <b>: " reflog-subject
// prefix — nil for a detached-HEAD stash ("On (no branch): …") or a message with neither prefix (a
// `stash store`-restored entry — %gs is read for exactly this reason, not %s, since %s
// would not even survive a store restore the way the reflog subject does).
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

// parseStashIndex extracts N out of a %gd field shaped "stash@{N}".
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

// isStackStashHeader recognises a stack entry's own header record by %gd's "stash@{" prefix —
// unambiguous against any numstat row, which never starts with that literal.
func isStackStashHeader(rec []byte) bool {
	return bytes.HasPrefix(rec, []byte("stash@{"))
}

// isRenameNumstatRecord reports whether rec is a rename's own numstat header — %x1f is never
// involved here, this is diff-tree's own tab-separated "additions\tdeletions\tpath" numstat shape
// (ParseNumstatRecords' own framing) — with an EMPTY path field, meaning the next two records are
// its originalPath/path pair, not ordinary numstat continuations. first strips the leading "\n"
// (present only on the very first numstat record of a header's own diffstat block) before
// checking, since that record is otherwise indistinguishable in shape from any other.
func isRenameNumstatRecord(rec []byte, first bool) bool {
	if first {
		rec = bytes.TrimPrefix(rec, []byte("\n"))
	}
	fields := SplitLimitedFields(rec, '\t', 3)
	return len(fields) == 3 && len(fields[2]) == 0
}

// collectNumstatRecs gathers one header's own diffstat block — every record from i up to (but not
// including) the next header — and returns it along with the index to resume the outer walk from.
// A rename's own two path records are consumed structurally, by position (isRenameNumstatRecord),
// never tested against isStackStashHeader: a renamed file whose own name happens to be
// header-shaped (literally "stash@{0}") would otherwise be mistaken for the next entry's header,
// misframing the list.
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

// parseStashRecords is ParseStashList's own record walk (probe 12): the leading "\n" on the first
// numstat record, untracked-only entries with zero numstat records, header detection against
// arbitrary paths. subjects supplies every entry's baseSubject, keyed by baseSha
// (StashBaseSubjectArgs' own batch read) — nil/absent resolves to "" rather than erroring
// (model/stash.ts's own "should never fail to render over a lookup gap" doc comment).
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

// ParseStashList parses StashListArgs' own raw -z output into StashEntry rows: every header record is followed by zero (no tracked
// changes at all — an untracked-only stash, confirmed against real git 2.43) or more numstat
// records for that entry, the FIRST of which carries a literal leading "\n" (stash list is
// log-shaped: the blank-line separator between a commit header and its diffstat survives even
// under -z, confirmed against real git output, not assumed) that parseStashRecords strips before
// the existing ParseNumstatRecords sees it; every record after that follows diff-tree's own -M -C
// -z framing exactly, so the same parser applies unchanged.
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

// ParseStashBaseSubjects parses StashBaseSubjectArgs' own `%H%x1f%s -z` batch output into a
// sha -> subject map.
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
