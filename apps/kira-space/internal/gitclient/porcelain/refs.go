package porcelain

import (
	"bytes"
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
)

// RefsFormat is refs.list's eleven-field for-each-ref format, %00-delimited: %(taggername) is
// attacker-controlled and can carry 0x1f (verified on git 2.43), shifting later fields. NUL is the only
// safe delimiter.
const RefsFormat = "%(refname)%00%(objectname)%00%(objecttype)%00%(upstream)%00%(upstream:track)%00" +
	"%(committerdate:unix)%00%(HEAD)%00%(*objectname)%00%(worktreepath)%00%(taggername)%00%(taggerdate:unix)%00"

// refsFieldCount is RefsFormat's own field count.
const refsFieldCount = 11

// TagRefsFormat adds the annotation subject and body, NUL-framed since a body can contain newlines. git
// still appends "\n" after the final %00; see parseRefRowsNUL.
const TagRefsFormat = RefsFormat + "%(contents:subject)%00%(contents:body)%00"

// tagRefsFieldCount is TagRefsFormat's own field count.
const tagRefsFieldCount = 13

// HeadsRefsArgs lists branches and remote branches in committer-date order. --exclude drops
// refs/remotes/<remote>/HEAD, which would show a phantom badge and a checkout-able "HEAD" row that fails.
func HeadsRefsArgs() []string {
	return []string{
		"for-each-ref", "--format=" + RefsFormat, "--sort=-committerdate",
		"--exclude=refs/remotes/*/HEAD", "refs/heads", "refs/remotes",
	}
}

// TagRefsArgs is refs.list's tags-only spawn — version-aware sort (: v10 after v9, which git does
// correctly and no client-side sort should reimplement).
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

// RefRow mirrors @kira/git-ipc's own RefRow field for field (encoding rule: undefined fields are
// omitted, never present-and-null). ObjectType is parsed but never crosses the wire (json:"-").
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
	// G27 %(worktreepath) is an absolute worktree directory (tier 1), not a repository- relative
	// file path -- normalized to NFC so it agrees with Identify's own already-composed Root when
	// gitsession's subtractOwnWorktree compares the two.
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

// splitNULRecords groups a stream where every field ends in %00. git appends "\n" per record, so the raw
// stream is `<f1>\0...<fN>\0\n...`: after splitting on NUL, each n-th token starts with "\n" and the last
// part is "\n".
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
