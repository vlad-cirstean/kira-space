package porcelain

import (
	"fmt"
	"strconv"
)

// NameStatusArgs builds commit.detail's file-list spawn; `-M -C` enables rename/copy detection, and
// from == nil diffs a root commit with `--root`.
func NameStatusArgs(from *string, to string) []string {
	args := []string{"diff-tree", "-r", "--no-commit-id", "--name-status", "-M", "-C", "-z"}
	return appendRevPair(args, from, to)
}

// RangeNameStatusArgs is NameStatusArgs without -C: a PR range lists a copy as added, as GitHub
// does, and -C costs more with many files.
func RangeNameStatusArgs(from *string, to string) []string {
	args := []string{"diff-tree", "-r", "--no-commit-id", "--name-status", "-M", "-z"}
	return appendRevPair(args, from, to)
}

// RangeNumstatArgs lists a range's per-file line counts with the same `-M -C` as NameStatusArgs,
// so the path set matches it.
func RangeNumstatArgs(from *string, to string) []string {
	args := []string{"diff-tree", "-r", "--no-commit-id", "--numstat", "-M", "-C", "-z"}
	return appendRevPair(args, from, to)
}

func appendRevPair(args []string, from *string, to string) []string {
	if from == nil {
		return append(args, "--root", to)
	}
	return append(args, *from, to)
}

// FileChangeKind mirrors @kira/git-ipc's.
type FileChangeKind string

const (
	FileAdded       FileChangeKind = "added"
	FileModified    FileChangeKind = "modified"
	FileDeleted     FileChangeKind = "deleted"
	FileRenamed     FileChangeKind = "renamed"
	FileCopied      FileChangeKind = "copied"
	FileTypeChanged FileChangeKind = "typeChanged"
	FileUnmerged    FileChangeKind = "unmerged"
)

// FileChange matches @kira/git-ipc's; OriginalPath/Similarity are omitempty pointers, never
// present-and-null.
type FileChange struct {
	Kind         FileChangeKind `json:"kind"`
	Path         string         `json:"path"`
	OriginalPath *string        `json:"originalPath,omitempty"`
	Similarity   *int           `json:"similarity,omitempty"`
}

// NumstatEntry is one `--numstat` row keyed by its new path; a Binary row (counts `-`) has 0 lines.
type NumstatEntry struct {
	Path         string
	OriginalPath string // set for a rename/copy row
	Added        int
	Deleted      int
	Binary       bool
}

// ParseNumstatRecords parses NUL-split numstat records; a rename/copy row has an empty third field
// and takes two path records; ending mid-rename is an error.
func ParseNumstatRecords(records [][]byte) ([]NumstatEntry, error) {
	var out []NumstatEntry
	for i := 0; i < len(records); i++ {
		fields := SplitLimitedFields(records[i], '\t', 3)
		if len(fields) != 3 {
			return nil, fmt.Errorf("porcelain: numstat record %q has %d tab fields, want 3", records[i], len(fields))
		}
		addStr, delStr, path := string(fields[0]), string(fields[1]), string(fields[2])

		if path == "" {
			if i+2 >= len(records) {
				return nil, fmt.Errorf("porcelain: numstat record set ends mid-rename at index %d", i)
			}
			added, deleted, binary, err := parseCounts(addStr, delStr)
			if err != nil {
				return nil, err
			}
			out = append(out, NumstatEntry{OriginalPath: string(records[i+1]), Path: string(records[i+2]), Added: added, Deleted: deleted, Binary: binary})
			i += 2
			continue
		}

		added, deleted, binary, err := parseCounts(addStr, delStr)
		if err != nil {
			return nil, err
		}
		out = append(out, NumstatEntry{Path: path, Added: added, Deleted: deleted, Binary: binary})
	}
	return out, nil
}

func parseCounts(addStr, delStr string) (added, deleted int, binary bool, err error) {
	if addStr == "-" && delStr == "-" {
		return 0, 0, true, nil
	}
	if added, err = strconv.Atoi(addStr); err != nil {
		return 0, 0, false, fmt.Errorf("porcelain: numstat additions %q: %w", addStr, err)
	}
	if deleted, err = strconv.Atoi(delStr); err != nil {
		return 0, 0, false, fmt.Errorf("porcelain: numstat deletions %q: %w", delStr, err)
	}
	return added, deleted, false, nil
}

// ParseNameStatusRecords parses `--name-status -M -C -z`: a type letter, then one path (A/M/D/T/U)
// or two (R/C); unknown letters error.
func ParseNameStatusRecords(records [][]byte) ([]FileChange, error) {
	var out []FileChange
	for i := 0; i < len(records); i++ {
		code := string(records[i])
		if code == "" {
			return nil, fmt.Errorf("porcelain: empty name-status type record at index %d", i)
		}
		letter := code[0]
		switch letter {
		case 'A', 'M', 'D', 'T', 'U':
			if i+1 >= len(records) {
				return nil, fmt.Errorf("porcelain: name-status record set ends after %q at index %d", code, i)
			}
			out = append(out, FileChange{Kind: nameStatusKind(letter), Path: string(records[i+1])})
			i++
		case 'R', 'C':
			if i+2 >= len(records) {
				return nil, fmt.Errorf("porcelain: name-status record set ends mid-%c at index %d", letter, i)
			}
			score := 0
			if len(code) > 1 {
				s, err := strconv.Atoi(code[1:])
				if err != nil {
					return nil, fmt.Errorf("porcelain: name-status similarity %q: %w", code, err)
				}
				score = s
			}
			orig := string(records[i+1])
			out = append(out, FileChange{
				Kind: nameStatusKind(letter), OriginalPath: &orig, Path: string(records[i+2]), Similarity: &score,
			})
			i += 2
		default:
			return nil, fmt.Errorf("porcelain: unrecognised name-status letter %q", code)
		}
	}
	return out, nil
}

func nameStatusKind(letter byte) FileChangeKind {
	switch letter {
	case 'A':
		return FileAdded
	case 'M':
		return FileModified
	case 'D':
		return FileDeleted
	case 'T':
		return FileTypeChanged
	case 'U':
		return FileUnmerged
	case 'R':
		return FileRenamed
	case 'C':
		return FileCopied
	}
	return ""
}
