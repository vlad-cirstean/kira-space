package porcelain

import (
	"fmt"
	"strconv"
	"strings"
)

// LogFormat is %x00-separated: git keeps a literal 0x1f in hostile names; update FieldCount and
// ParseLogRecord with any reorder.
const LogFormat = "%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%D%x00%s"

const FieldCount = 10

// logBaseArgs is the walk's argv prefix: decorate=full classifies refs, date-order puts children
// first, -z NUL-terminates records, and refs/remotes/<remote>/HEAD is excluded.
func logBaseArgs(format string) []string {
	return []string{
		"log", "--decorate=full", "--decorate-refs-exclude=refs/remotes/*/HEAD",
		"--date-order", "-z", "--format=" + format,
	}
}

// RangeToken builds a RangeSpec's two-dot `<base>..<branch>` token, so no caller drifts to
// three-dot.
func RangeToken(r RangeSpec) string {
	return r.Base + ".." + r.Branch
}

// RevSetArgs selects spec's rev set for the walk, count query and tail scan; `--all` excludes
// refs/kira/* and, when set, refs/stash.
func RevSetArgs(spec WalkSpec) []string {
	var args []string
	switch {
	case spec.Range != nil:
		args = append(args, RangeToken(*spec.Range))
	case spec.Scope == "head":
		args = append(args, "HEAD")
	default: // "all" or unset: the server's default scope
		args = append(args, "--exclude=refs/kira/*")
		if spec.ExcludeStash {
			args = append(args, "--exclude=refs/stash")
		}
		args = append(args, "--all")
	}
	if spec.IncludeStash {
		args = append(args, spec.StashShas...)
	}
	return args
}

// WalkArgs is RevSetArgs plus "--": without it a worktree file named like a rev makes git fail as
// ambiguous.
func WalkArgs(spec WalkSpec) []string { return append(RevSetArgs(spec), "--") }

func LogSessionArgs(spec WalkSpec) []string {
	return append(logBaseArgs(LogFormat), WalkArgs(spec)...)
}

// LogSessionSkipArgs is LogSessionArgs with `--skip`, for logsession's reclaim path.
func LogSessionSkipArgs(spec WalkSpec, skip int) []string {
	args := logBaseArgs(LogFormat)
	args = append(args, "--skip="+strconv.Itoa(skip))
	return append(args, WalkArgs(spec)...)
}

// ScanFormat is LogFormat plus the raw body, NUL-delimited like every field.
const ScanFormat = LogFormat + "%x00%b"

const ScanFieldCount = 11

// LogScanArgs is LogSessionArgs with ScanFormat: the argv differs only in the format token, so
// loaded rows prefix the scan.
func LogScanArgs(spec WalkSpec) []string {
	return append(logBaseArgs(ScanFormat), WalkArgs(spec)...)
}

// parseIdentities parses the author and committer field blocks shared by LogFormat and ScanFormat.
func parseIdentities(fields [][]byte) (author, committer CommitIdentity, err error) {
	authorTime, err := parseUnixSeconds(fields[4])
	if err != nil {
		return CommitIdentity{}, CommitIdentity{}, fmt.Errorf("porcelain: author time: %w", err)
	}
	committerTime, err := parseUnixSeconds(fields[7])
	if err != nil {
		return CommitIdentity{}, CommitIdentity{}, fmt.Errorf("porcelain: committer time: %w", err)
	}
	author = CommitIdentity{Name: string(fields[2]), Email: string(fields[3]), Timestamp: authorTime}
	committer = CommitIdentity{Name: string(fields[5]), Email: string(fields[6]), Timestamp: committerTime}
	return author, committer, nil
}

// ParseLogRecord parses one LogFormat record already split into FieldCount fields.
func ParseLogRecord(fields [][]byte) (CommitRecord, error) {
	if len(fields) != FieldCount {
		return CommitRecord{}, fmt.Errorf("porcelain: log record has %d fields, want %d", len(fields), FieldCount)
	}

	author, committer, err := parseIdentities(fields)
	if err != nil {
		return CommitRecord{}, err
	}
	decoration, err := parseDecoration(string(fields[8]))
	if err != nil {
		return CommitRecord{}, err
	}

	return CommitRecord{
		SHA:        string(fields[0]),
		Parents:    parseParents(fields[1]),
		Author:     author,
		Committer:  committer,
		Decoration: decoration,
		Subject:    string(fields[9]),
	}, nil
}

// ParseLogRecordFromRaw parses one `-z`-terminated LogFormat record, splitting by fixed field
// count.
func ParseLogRecordFromRaw(raw []byte) (CommitRecord, error) {
	fields, err := splitOneNULRecord(raw, FieldCount)
	if err != nil {
		return CommitRecord{}, err
	}
	return ParseLogRecord(fields)
}

type ScanRecord struct {
	SHA       string
	Subject   string
	Body      string
	Author    CommitIdentity
	Committer CommitIdentity
}

// ParseScanRecord parses one ScanFormat record; %P and %D are dropped: this backend never walks
// refs/stash.
func ParseScanRecord(fields [][]byte) (ScanRecord, error) {
	if len(fields) != ScanFieldCount {
		return ScanRecord{}, fmt.Errorf("porcelain: scan record has %d fields, want %d", len(fields), ScanFieldCount)
	}

	author, committer, err := parseIdentities(fields)
	if err != nil {
		return ScanRecord{}, err
	}

	// git emits a trailing "\n" before the record's NUL; trimmed once, so a body's own trailing
	// blank lines stay.
	body := string(fields[10])
	body = strings.TrimSuffix(body, "\n")

	return ScanRecord{
		SHA:       string(fields[0]),
		Subject:   string(fields[9]),
		Body:      body,
		Author:    author,
		Committer: committer,
	}, nil
}

func parseParents(field []byte) []string {
	trimmed := strings.TrimSpace(string(field))
	if trimmed == "" {
		return nil
	}
	return strings.Fields(trimmed)
}

func parseUnixSeconds(field []byte) (int64, error) {
	return strconv.ParseInt(string(field), 10, 64)
}

func parseDecoration(raw string) ([]DecorationRef, error) {
	if raw == "" {
		return nil, nil
	}
	tokens := strings.Split(raw, ", ")
	refs := make([]DecorationRef, 0, len(tokens))
	for _, token := range tokens {
		ref, keep, err := parseDecorationToken(token)
		if err != nil {
			return nil, err
		}
		if !keep {
			continue
		}
		refs = append(refs, ref)
	}
	return refs, nil
}

// parseDecorationToken classifies a `%D` token by full-ref prefix; an unrecognised bare token is
// ignored, not an error.
func parseDecorationToken(token string) (ref DecorationRef, keep bool, err error) {
	switch {
	case token == "HEAD":
		return DecorationRef{Kind: DecorationHead}, true, nil
	case strings.HasPrefix(token, "HEAD -> "):
		name := strings.TrimPrefix(token, "HEAD -> ")
		name = strings.TrimPrefix(name, "refs/heads/")
		return DecorationRef{Kind: DecorationBranch, Name: name, IsHead: true}, true, nil
	case strings.HasPrefix(token, "tag: "):
		name := strings.TrimPrefix(token, "tag: ")
		name = strings.TrimPrefix(name, "refs/tags/")
		return DecorationRef{Kind: DecorationTag, Name: name}, true, nil
	case token == "refs/stash":
		// Only refs/stash itself is a commit decoration, so Index is always 0 here.
		return DecorationRef{Kind: DecorationStash, Index: 0}, true, nil
	case strings.HasPrefix(token, "refs/heads/"):
		return DecorationRef{Kind: DecorationBranch, Name: strings.TrimPrefix(token, "refs/heads/")}, true, nil
	case strings.HasPrefix(token, "refs/remotes/"):
		return DecorationRef{Kind: DecorationRemoteBranch, Name: strings.TrimPrefix(token, "refs/remotes/")}, true, nil
	case strings.HasPrefix(token, "refs/tags/"):
		return DecorationRef{Kind: DecorationTag, Name: strings.TrimPrefix(token, "refs/tags/")}, true, nil
	case strings.HasPrefix(token, "refs/"):
		return DecorationRef{Kind: DecorationBranch, Name: token}, true, nil
	default:
		return DecorationRef{}, false, nil
	}
}
