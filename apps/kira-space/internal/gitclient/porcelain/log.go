package porcelain

import (
	"fmt"
	"strconv"
	"strings"
)

// LogFormat is %x00-separated, not %x1f: git keeps a literal 0x1f in a hostile author name or email, shifting later fields; NUL never appears in field values.
// Update FieldCount and ParseLogRecord indices with any reorder.
const LogFormat = "%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%D%x00%s"

// FieldCount is LogFormat's own field count.
const FieldCount = 10

// logBaseArgs is the walk's fixed argv prefix. decorate=full is required to classify refs (parseDecorationToken); date-order keeps children before parents;
// -z NUL-terminates records, grouped by FieldGrouper. --decorate-refs-exclude drops refs/remotes/<remote>/HEAD, avoiding a phantom origin/HEAD badge.
func logBaseArgs(format string) []string {
	return []string{
		"log", "--decorate=full", "--decorate-refs-exclude=refs/remotes/*/HEAD",
		"--date-order", "-z", "--format=" + format,
	}
}

// RangeToken builds a RangeSpec's two-dot `<base>..<branch>` token, the one construction site shared by the range walk and CountRangeArgs
// so no caller drifts to three-dot.
func RangeToken(r RangeSpec) string {
	return r.Base + ".." + r.Branch
}

// RevSetArgs selects spec's rev set for the walk, remaining-count query and tail scan so all see the same commits.
// `--all` first excludes refs/kira/* (`--exclude` must precede it) and refs/stash when spec.ExcludeStash is set.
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

// WalkArgs is RevSetArgs plus a closing "--", the tail every log/rev-list/scan argv builder
// uses: without it a worktree file named like a rev (HEAD) makes git fail as ambiguous.
func WalkArgs(spec WalkSpec) []string { return append(RevSetArgs(spec), "--") }

// LogSessionArgs is the paged walk's full argv: the fixed log vocabulary plus spec's rev set.
func LogSessionArgs(spec WalkSpec) []string {
	return append(logBaseArgs(LogFormat), WalkArgs(spec)...)
}

// LogSessionSkipArgs is LogSessionArgs with `--skip`, the resume-by-respawn argv of logsession's reclaim path.
func LogSessionSkipArgs(spec WalkSpec, skip int) []string {
	args := logBaseArgs(LogFormat)
	args = append(args, "--skip="+strconv.Itoa(skip))
	return append(args, WalkArgs(spec)...)
}

// ScanFormat is LogFormat plus the raw body, %x00-delimited like every field, so a stray 0x1f, newline or any byte but NUL stays harmless.
const ScanFormat = LogFormat + "%x00%b"

// ScanFieldCount is ScanFormat's own field count.
const ScanFieldCount = 11

// LogScanArgs is LogSessionArgs with ScanFormat: one --date-order walk over one rev set, so loaded rows prefix the scan and buildCommitHits concatenates without sorting.
// Keep --decorate=full and its exclude: the argv must differ only in the format token.
func LogScanArgs(spec WalkSpec) []string {
	return append(logBaseArgs(ScanFormat), WalkArgs(spec)...)
}

// parseIdentities parses the author/committer field blocks shared by LogFormat and ScanFormat (fields[2:5] and [5:8]: name, email,
// unix-seconds) into a CommitIdentity pair.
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

// ParseLogRecord parses one LogFormat record already split into exactly FieldCount fields (a FieldGrouper's output, or ParseLogRecordFromRaw's);
// NUL-delimited fields leave no last-field absorption to do.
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

// ParseLogRecordFromRaw parses one `-z`-terminated LogFormat record directly. Field and record delimiters
// are the same NUL byte, so it splits by fixed field count (splitOneNULRecord).
func ParseLogRecordFromRaw(raw []byte) (CommitRecord, error) {
	fields, err := splitOneNULRecord(raw, FieldCount)
	if err != nil {
		return CommitRecord{}, err
	}
	return ParseLogRecord(fields)
}

// ScanRecord is one tail-scan record: every field gitsearch matches on, and nothing else.
type ScanRecord struct {
	SHA       string
	Subject   string
	Body      string
	Author    CommitIdentity
	Committer CommitIdentity
}

// ParseScanRecord parses one ScanFormat record. %P and %D are dropped unparsed: this backend never walks
// refs/stash, so there is nothing to filter and no per-record decoration cost over a 100k-commit walk.
func ParseScanRecord(fields [][]byte) (ScanRecord, error) {
	if len(fields) != ScanFieldCount {
		return ScanRecord{}, fmt.Errorf("porcelain: scan record has %d fields, want %d", len(fields), ScanFieldCount)
	}

	author, committer, err := parseIdentities(fields)
	if err != nil {
		return ScanRecord{}, err
	}

	// git emits a trailing "\n" before the record's NUL; trimmed exactly once, so a body with a genuine trailing blank line keeps
	// every newline but that one.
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

// parseParents splits %P's space-separated sha list, empty for a root commit.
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

// parseDecoration splits %D's ", "-separated list and classifies each token; empty for a commit with no ref pointing at it.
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

// parseDecorationToken classifies a `%D` token by full-ref prefix (--decorate=full is required: short names cannot separate heads from tags).
// An unrecognised bare token (`grafted`, `replaced`) is an annotation, ignored rather than failing the walk.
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
		// Only refs/stash itself is a commit decoration (it names stash@{0}; deeper entries have no direct ref), so Index is always 0 here.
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
