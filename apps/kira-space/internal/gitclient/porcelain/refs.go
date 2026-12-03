package porcelain

import (
	"bytes"
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// RefsFormat is refs.list's own eleven-field for-each-ref format, %00-delimited (not %1f):
// %(taggername) is attacker-controlled (a tag's tagger identity) and CAN carry a literal
// 0x1f — verified against real git 2.43 — which would silently shift %(taggerdate:unix) and, on
// TagRefsFormat's own extension, the annotation's subject/body after it. NUL is the one byte git
// guarantees can never appear inside any of its own field values, so it is the only delimiter safe
// in any position. Every field, the last included, is NUL-terminated: %(worktreepath) can carry a
// raw newline, so records are framed by field count, not by the \n for-each-ref appends.
// Probed against real git 2.43: both %1f and %00 expand under for-each-ref's own %NN escape syntax
// (distinct from `git log --pretty`'s %x1f/%x00, which LogFormat uses instead).
const RefsFormat = "%(refname)%00%(objectname)%00%(objecttype)%00%(upstream)%00%(upstream:track)%00" +
	"%(committerdate:unix)%00%(HEAD)%00%(*objectname)%00%(worktreepath)%00%(taggername)%00%(taggerdate:unix)%00"

// refsFieldCount is RefsFormat's own field count.
const refsFieldCount = 11

// TagRefsFormat is the tags-only scope's own format — RefsFormat plus the annotation's
// subject/body, %00-delimited same as every other field and NUL-terminated: an annotation
// body legally contains raw newlines, so this one spawn is NUL-framed rather than LF-framed.
// git still appends its own trailing "\n" after the literal %00 — parseRefRowsNUL's
// own doc comment covers the resulting byte layout in detail.
const TagRefsFormat = RefsFormat + "%(contents:subject)%00%(contents:body)%00"

// tagRefsFieldCount is TagRefsFormat's own field count.
const tagRefsFieldCount = 13

// HeadsRefsArgs is refs.list's branches+remote-branches spawn — committer-date order, upstream's
// own sort for the branch picker. --exclude drops refs/remotes/<remote>/HEAD, the symbolic pointer
// every `git clone`d repo carries — left in, it showed as a phantom third badge alongside the real
// default branch's own remote tracking badge, appeared in the branch picker as a checkout-able row,
// and attempting that checkout failed outright ("HEAD" is not a legal branch name). Verified
// against real git 2.43: --exclude combines with the positive refs/heads/refs/remotes patterns
// rather than replacing them.
func HeadsRefsArgs() []string {
	return []string{
		"for-each-ref", "--format=" + RefsFormat, "--sort=-committerdate",
		"--exclude=refs/remotes/*/HEAD", "refs/heads", "refs/remotes",
	}
}

// TagRefsArgs is refs.list's tags-only spawn — version-aware sort (§7.9: v10 after v9, which git
// does correctly and no client-side sort should reimplement).
func TagRefsArgs() []string {
	return []string{"for-each-ref", "--format=" + TagRefsFormat, "--sort=-v:refname", "refs/tags"}
}

// RefTrack mirrors @kira/git-ipc's own RefTrack — ahead/behind counts against an upstream.
type RefTrack struct {
	Ahead  int `json:"ahead"`
	Behind int `json:"behind"`
}

// TagAnnotation mirrors @kira/git-ipc's own TagAnnotation — present only for an annotated tag
// (probe P3: a lightweight tag's %(contents:subject) borrows the pointed-at commit's subject,
// which this type must never store).
type TagAnnotation struct {
	Tagger  string `json:"tagger"`
	Date    int64  `json:"date"`
	Subject string `json:"subject"`
	Body    string `json:"body"`
}

// RefRow mirrors @kira/git-ipc's own RefRow field for field (D5's encoding rule: undefined fields
// are omitted, never present-and-null). ObjectType is parsed but never crosses the wire (json:"-").
type RefRow struct {
	Refname        string  `json:"refname"`
	Kind           string  `json:"kind"` // "branch" | "remoteBranch" | "tag"
	ShortName      string  `json:"shortName"`
	ObjectID       string  `json:"objectId"`
	PeeledObjectID *string `json:"peeledObjectId,omitempty"`
	Upstream       *string `json:"upstream,omitempty"`
	// Track is RefTrack{...}, the string "gone", or nil (omitted) — a three-way union Go has no
	// direct equivalent for; `any` reproduces the wire shape byte-identically at the cost of a
	// caller-visible type switch, which this field's one caller (refs.list's handler) already does.
	Track         any            `json:"track,omitempty"`
	CommitterDate int64          `json:"committerDate"`
	IsHead        bool           `json:"isHead"`
	CheckedOutIn  *string        `json:"checkedOutIn,omitempty"`
	Annotation    *TagAnnotation `json:"annotation,omitempty"`

	ObjectType string `json:"-"`
}

var trackAheadRe = regexp.MustCompile(`ahead (\d+)`)
var trackBehindRe = regexp.MustCompile(`behind (\d+)`)

func parseTrack(raw string) any {
	if raw == "" {
		return nil
	}
	if raw == "[gone]" {
		return "gone"
	}
	track := RefTrack{}
	if m := trackAheadRe.FindStringSubmatch(raw); m != nil {
		track.Ahead, _ = strconv.Atoi(m[1])
	}
	if m := trackBehindRe.FindStringSubmatch(raw); m != nil {
		track.Behind, _ = strconv.Atoi(m[1])
	}
	return track
}

func classifyRef(refname string) (kind, shortName string) {
	switch {
	case strings.HasPrefix(refname, "refs/heads/"):
		return "branch", refname[len("refs/heads/"):]
	case strings.HasPrefix(refname, "refs/remotes/"):
		return "remoteBranch", refname[len("refs/remotes/"):]
	default:
		return "tag", strings.TrimPrefix(refname, "refs/tags/")
	}
}

func nonEmptyPtr(s string) *string {
	if s == "" {
		return nil
	}
	v := s
	return &v
}

// parseRefRow parses one already-split for-each-ref record — fields must be exactly refsFieldCount
// (withSubject false) or tagRefsFieldCount (true) entries long, one per RefsFormat/TagRefsFormat
// field in order (F3: NUL-delimited fields arrive pre-split, never re-split here).
func parseRefRow(fields [][]byte, withSubject bool) (RefRow, error) {
	n := refsFieldCount
	if withSubject {
		n = tagRefsFieldCount
	}
	if len(fields) != n {
		return RefRow{}, fmt.Errorf("porcelain: ref record has %d fields, want %d", len(fields), n)
	}

	refname := string(fields[0])
	objectID := string(fields[1])
	objectType := string(fields[2])
	upstream := string(fields[3])
	trackRaw := string(fields[4])
	committerDate, _ := strconv.ParseInt(string(fields[5]), 10, 64)
	headMarker := string(fields[6])
	peeled := string(fields[7])
	// G27 D5c: %(worktreepath) is an absolute worktree directory (D2 tier 1), not a repository-
	// relative file path -- normalized to NFC so it agrees with Identify's own already-composed
	// Root (D5a) when gitsession's subtractOwnWorktree compares the two (F4).
	worktreePath := gitpath.NFC(string(fields[8]))
	taggerName := string(fields[9])
	taggerDate := string(fields[10])
	var subject, body string
	if withSubject {
		subject = string(fields[11])
		body = string(fields[12])
	}

	kind, shortName := classifyRef(refname)
	isTag := objectType == "tag"

	var annotation *TagAnnotation
	if isTag && taggerName != "" {
		date, _ := strconv.ParseInt(taggerDate, 10, 64)
		annotation = &TagAnnotation{Tagger: taggerName, Date: date, Subject: subject, Body: body}
	}

	return RefRow{
		Refname: refname, Kind: kind, ShortName: shortName,
		ObjectID: objectID, PeeledObjectID: nonEmptyPtr(peeled),
		Upstream: nonEmptyPtr(upstream), Track: parseTrack(trackRaw),
		CommitterDate: committerDate, IsHead: headMarker == "*",
		CheckedOutIn: nonEmptyPtr(worktreePath), Annotation: annotation,
		ObjectType: objectType,
	}, nil
}

// ParseRefRows parses HeadsRefsArgs' own stream (withSubject=false) or TagRefsArgs'
// (withSubject=true). Both are NUL-framed: an annotation body or a worktree path can contain a raw
// newline.
func ParseRefRows(raw []byte, withSubject bool) ([]RefRow, error) {
	n := refsFieldCount
	if withSubject {
		n = tagRefsFieldCount
	}
	records, err := splitNULRecords(raw, n)
	if err != nil {
		return nil, fmt.Errorf("porcelain: refs stream: %w", err)
	}
	if records == nil {
		return nil, nil
	}
	rows := make([]RefRow, 0, len(records))
	for _, fields := range records {
		row, err := parseRefRow(fields, withSubject)
		if err != nil {
			return nil, err
		}
		rows = append(rows, row)
	}
	return rows, nil
}

// splitNULRecords groups a for-each-ref stream whose format ends every field with %00. git still
// appends its own "\n" after each formatted record, so the raw stream is
// `<f1>\0...<fN>\0\n<f1>\0...<fN>\0\n`: splitting the whole stream on NUL yields a flat token list
// where every n-th token after the first record carries that "\n" glued on its front, and the last
// split part is exactly "\n". Grouping n tokens per record finds each boundary, the same principle
// FieldGrouper applies to LogFormat/ScanFormat. Empty input is zero records.
func splitNULRecords(raw []byte, n int) ([][][]byte, error) {
	if len(raw) == 0 {
		return nil, nil
	}
	parts := bytes.Split(raw, []byte{0})
	last := parts[len(parts)-1]
	if string(last) != "\n" {
		return nil, fmt.Errorf("unexpected trailing bytes: %q", last)
	}
	tokens := parts[:len(parts)-1]
	if len(tokens)%n != 0 {
		return nil, fmt.Errorf("%d fields, not a multiple of %d", len(tokens), n)
	}
	records := make([][][]byte, 0, len(tokens)/n)
	for i := 0; i < len(tokens); i += n {
		group := make([][]byte, n)
		copy(group, tokens[i:i+n])
		if i > 0 {
			if len(group[0]) == 0 || group[0][0] != '\n' {
				return nil, fmt.Errorf("record %d missing its leading newline", i/n)
			}
			group[0] = group[0][1:]
		}
		records = append(records, group)
	}
	return records, nil
}
