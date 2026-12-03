package porcelain

import (
	"bytes"
	"fmt"
	"regexp"
	"strconv"
)

// FileDiffArgs is one file's unified patch from a commit against a chosen parent. originalPath must be named alongside path
// for a rename to render as a rename; from == nil diffs a root commit against the empty tree.
func FileDiffArgs(from *string, to, path string, originalPath *string) []string {
	args := []string{
		"diff-tree", "-r", "-p", "-M", "-C", "--no-commit-id",
		"--no-color", "--no-ext-diff", "--no-textconv", "-z", "--unified=3",
	}
	args = appendRevPair(args, from, to)
	args = append(args, "--")
	if originalPath != nil {
		args = append(args, *originalPath, path)
	} else {
		args = append(args, path)
	}
	return args
}

// WorktreeDiffArgs is the drift re-map spawn: rev's version of path against the working tree, renames off (a re-map tracks one path).
// No --no-optional-locks: after the subcommand it is git-level only and exits 129; buildArgv places it ahead of "diff".
func WorktreeDiffArgs(rev, path string) []string {
	return []string{
		"diff", "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames", "-z", "--unified=3",
		rev, "--", path,
	}
}

// DiffLineKind mirrors @kira/git-ipc's DiffLineKind.
type DiffLineKind string

const (
	LineContext DiffLineKind = "context"
	LineAdd     DiffLineKind = "add"
	LineDel     DiffLineKind = "del"
)

// DiffLine mirrors @kira/git-ipc's DiffLine; OldLine/NewLine are omitempty pointers (undefined on the wire when not meaningful for Kind).
type DiffLine struct {
	Kind           DiffLineKind `json:"kind"`
	Text           string       `json:"text"`
	OldLine        *int         `json:"oldLine,omitempty"`
	NewLine        *int         `json:"newLine,omitempty"`
	NoNewlineAtEof bool         `json:"noNewlineAtEof"`
}

// DiffHunk mirrors @kira/git-ipc's DiffHunk.
type DiffHunk struct {
	OldStart int        `json:"oldStart"`
	OldLines int        `json:"oldLines"`
	NewStart int        `json:"newStart"`
	NewLines int        `json:"newLines"`
	Heading  string     `json:"heading"`
	Lines    []DiffLine `json:"lines"`
}

// ParsedBodyKind is ParsedBody's discriminant, narrower than the wire's FileDiffBody: the binary arm carries object ids, not sizes,
// and there is no tooLarge arm; only gitsession.FileDiff (cat-file round trip, size cap) decides those.
type ParsedBodyKind string

const (
	ParsedText   ParsedBodyKind = "text"
	ParsedBinary ParsedBodyKind = "binary"
	// ParsedLFSPointer: a single-hunk whole-content add/replace whose new-side text matches the LFS pointer spec's first three lines.
	ParsedLFSPointer ParsedBodyKind = "lfsPointer"
	ParsedEmpty      ParsedBodyKind = "empty"
)

// ParsedBody is ParseFileDiffBody's result.
type ParsedBody struct {
	Kind ParsedBodyKind

	Hunks []DiffHunk // ParsedText

	OldOID, NewOID string // ParsedBinary — from the header's own `index <old>..<new>` line

	LFSOID   string // ParsedLFSPointer — verbatim after "oid " (e.g. "sha256:<hex>")
	LFSBytes int64  // ParsedLFSPointer — the pointer's own "size" field

	// EmptyReason is "modeChangeOnly" (mode change, nothing else) or "identical" (any other empty body: a pure rename/copy,
	// or a header with no content marker).
	EmptyReason string
}

// FileDiffBodyKind mirrors @kira/git-ipc's FileDiffBody discriminant, including "tooLarge", which ParseFileDiffBody never
// produces: gitsession applies the cap over the raw patch.
type FileDiffBodyKind string

const (
	BodyText       FileDiffBodyKind = "text"
	BodyBinary     FileDiffBodyKind = "binary"
	BodyLFSPointer FileDiffBodyKind = "lfsPointer"
	BodyTooLarge   FileDiffBodyKind = "tooLarge"
	BodyEmpty      FileDiffBodyKind = "empty"
)

// FileDiffBody mirrors @kira/git-ipc's FileDiffBody union: Kind discriminant plus omitempty arm fields.
// gitsession.RepoEntry.FileDiff builds it; ParseFileDiffBody returns the narrower ParsedBody.
type FileDiffBody struct {
	Kind FileDiffBodyKind `json:"kind"`

	Hunks []DiffHunk `json:"hunks,omitempty"` // text

	OldBytes *int64 `json:"oldBytes,omitempty"` // binary
	NewBytes *int64 `json:"newBytes,omitempty"` // binary

	OID   string `json:"oid,omitempty"`   // lfsPointer
	Bytes int64  `json:"bytes,omitempty"` // lfsPointer, tooLarge

	LimitBytes int64 `json:"limitBytes,omitempty"` // tooLarge

	Reason string `json:"reason,omitempty"` // empty: "modeChangeOnly" | "identical"
}

var indexLineRe = regexp.MustCompile(`^index ([0-9a-f]+)\.\.([0-9a-f]+)(?: \d+)?$`)
var hunkHeaderRe = regexp.MustCompile(`^@@ -(\d+)(?:,(\d+))? \+(\d+)(?:,(\d+))? @@ ?(.*)$`)

// lfsPointerRe matches the LFS pointer spec's three required lines at the start of the new-side text; trailing extension lines are allowed.
var lfsPointerRe = regexp.MustCompile(`^version https://git-lfs\.github\.com/spec/v1\noid (sha256:[0-9a-f]{64})\nsize (\d+)(?:\n|$)`)

// ParseFileDiffBody parses one file's unified patch (FileDiffArgs' stdout, exactly one file) into ParsedBody. A hunk whose header
// disagrees with its line counts is an error, never a half-rendered result.
func ParseFileDiffBody(raw []byte) (ParsedBody, error) {
	if len(raw) == 0 {
		return ParsedBody{Kind: ParsedEmpty, EmptyReason: "identical"}, nil
	}

	lines := bytes.Split(bytes.TrimSuffix(raw, []byte("\n")), []byte("\n"))

	var oldOID, newOID string
	var sawOldMode, sawNewMode bool
	i := 0
	for ; i < len(lines); i++ {
		line := lines[i]
		switch {
		case bytes.HasPrefix(line, []byte("Binary files ")) && bytes.HasSuffix(line, []byte(" differ")):
			if oldOID == "" || newOID == "" {
				return ParsedBody{}, fmt.Errorf("porcelain: binary diff with no index line")
			}
			return ParsedBody{Kind: ParsedBinary, OldOID: oldOID, NewOID: newOID}, nil
		case bytes.HasPrefix(line, []byte("@@ ")):
			hunks, err := parseHunks(lines[i:])
			if err != nil {
				return ParsedBody{}, err
			}
			return lfsOrText(hunks), nil
		case bytes.HasPrefix(line, []byte("index ")):
			m := indexLineRe.FindSubmatch(line)
			if m == nil {
				return ParsedBody{}, fmt.Errorf("porcelain: unrecognised index line %q", line)
			}
			oldOID, newOID = string(m[1]), string(m[2])
		case bytes.HasPrefix(line, []byte("old mode ")):
			sawOldMode = true
		case bytes.HasPrefix(line, []byte("new mode ")):
			sawNewMode = true
		}
	}

	if sawOldMode && sawNewMode {
		return ParsedBody{Kind: ParsedEmpty, EmptyReason: "modeChangeOnly"}, nil
	}
	return ParsedBody{Kind: ParsedEmpty, EmptyReason: "identical"}, nil
}

// lfsOrText applies the LFS sniff to parsed hunks: exactly one hunk of only deletions or additions (a new pointer file, or a replaced oid;
// real LFS tooling never partially edits), whose new-side text matches the pointer spec.
func lfsOrText(hunks []DiffHunk) ParsedBody {
	if len(hunks) == 1 {
		hunk := hunks[0]
		allAddOrDel := true
		var newText bytes.Buffer
		var lastAdd *DiffLine
		for i := range hunk.Lines {
			line := &hunk.Lines[i]
			if line.Kind == LineContext {
				allAddOrDel = false
				break
			}
			if line.Kind == LineAdd {
				newText.WriteString(line.Text)
				newText.WriteByte('\n')
				lastAdd = line
			}
		}
		if allAddOrDel && lastAdd != nil {
			text := newText.String()
			if lastAdd.NoNewlineAtEof {
				text = text[:len(text)-1]
			}
			if m := lfsPointerRe.FindStringSubmatch(text); m != nil {
				size, err := strconv.ParseInt(m[2], 10, 64)
				if err == nil {
					return ParsedBody{Kind: ParsedLFSPointer, LFSOID: m[1], LFSBytes: size}
				}
			}
		}
	}
	return ParsedBody{Kind: ParsedText, Hunks: hunks}
}

// parseHunks parses lines (starting at the first "@@" header) into DiffHunk. Caller already
// trimmed any trailing empty split-artifact element.
func parseHunks(lines [][]byte) ([]DiffHunk, error) {
	var hunks []DiffHunk
	i := 0
	for i < len(lines) {
		m := hunkHeaderRe.FindSubmatch(lines[i])
		if m == nil {
			return nil, fmt.Errorf("porcelain: expected a hunk header, got %q", lines[i])
		}
		hunk, consumed, err := parseOneHunk(m, lines[i+1:])
		if err != nil {
			return nil, err
		}
		hunks = append(hunks, hunk)
		i += 1 + consumed
	}
	return hunks, nil
}

func parseHunkCount(numStr, countStr []byte) (start, count int, err error) {
	start, err = strconv.Atoi(string(numStr))
	if err != nil {
		return 0, 0, fmt.Errorf("porcelain: hunk header start %q: %w", numStr, err)
	}
	if len(countStr) == 0 {
		return start, 1, nil
	}
	count, err = strconv.Atoi(string(countStr))
	if err != nil {
		return 0, 0, fmt.Errorf("porcelain: hunk header count %q: %w", countStr, err)
	}
	return start, count, nil
}

// parseOneHunk parses a hunk header plus exactly its oldLines/newLines content lines; a `\ No newline at
// end of file` marker attaches to the previous line. Unsatisfied counts are an error.
func parseOneHunk(m [][]byte, rest [][]byte) (DiffHunk, int, error) {
	oldStart, oldLines, err := parseHunkCount(m[1], m[2])
	if err != nil {
		return DiffHunk{}, 0, err
	}
	newStart, newLines, err := parseHunkCount(m[3], m[4])
	if err != nil {
		return DiffHunk{}, 0, err
	}
	hunk := DiffHunk{OldStart: oldStart, OldLines: oldLines, NewStart: newStart, NewLines: newLines, Heading: string(m[5])}

	oldLineNo, newLineNo := oldStart, newStart
	oldSeen, newSeen := 0, 0
	consumed := 0
	for consumed < len(rest) {
		line := rest[consumed]
		// A "\ No newline at end of file" marker attaches to the line before it, checked ahead of the counts-satisfied break since it can
		// trail the last accepted line (each side of a modified no-trailing-newline file has its own marker).
		if len(line) > 0 && line[0] == '\\' {
			if len(hunk.Lines) == 0 {
				return DiffHunk{}, 0, fmt.Errorf("porcelain: %q with no preceding line", line)
			}
			hunk.Lines[len(hunk.Lines)-1].NoNewlineAtEof = true
			consumed++
			continue
		}
		if oldSeen >= oldLines && newSeen >= newLines {
			break
		}
		// diff.suppressBlankEmpty=true makes git print a bare empty line for a blank context line.
		// configOverrides forces it off; tolerated here as defense in depth.
		var marker byte
		var text string
		if len(line) == 0 {
			marker, text = ' ', ""
		} else {
			marker, text = line[0], string(line[1:])
		}
		switch marker {
		case ' ':
			old, new := oldLineNo, newLineNo
			hunk.Lines = append(hunk.Lines, DiffLine{Kind: LineContext, Text: text, OldLine: &old, NewLine: &new})
			oldLineNo++
			newLineNo++
			oldSeen++
			newSeen++
		case '-':
			old := oldLineNo
			hunk.Lines = append(hunk.Lines, DiffLine{Kind: LineDel, Text: text, OldLine: &old})
			oldLineNo++
			oldSeen++
		case '+':
			new := newLineNo
			hunk.Lines = append(hunk.Lines, DiffLine{Kind: LineAdd, Text: text, NewLine: &new})
			newLineNo++
			newSeen++
		default:
			return DiffHunk{}, 0, fmt.Errorf("porcelain: unrecognised hunk line marker %q in %q", marker, line)
		}
		consumed++
	}
	if oldSeen != oldLines || newSeen != newLines {
		return DiffHunk{}, 0, fmt.Errorf(
			"porcelain: hunk @@ -%d,%d +%d,%d @@ counts disagreed with its content (saw -%d +%d)",
			oldStart, oldLines, newStart, newLines, oldSeen, newSeen,
		)
	}
	return hunk, consumed, nil
}

// HasDeletedPostImage reports whether raw (WorktreeDiffArgs' stdout) shows an on-disk deletion ("deleted file mode" or "+++ /dev/null"
// before the first hunk); a never-tracked or identical file sets neither.
func HasDeletedPostImage(raw []byte) bool {
	lines := bytes.Split(raw, []byte("\n"))
	for _, line := range lines {
		if bytes.HasPrefix(line, []byte("@@ ")) {
			return false
		}
		if bytes.HasPrefix(line, []byte("deleted file mode")) || bytes.Equal(line, []byte("+++ /dev/null")) {
			return true
		}
	}
	return false
}
