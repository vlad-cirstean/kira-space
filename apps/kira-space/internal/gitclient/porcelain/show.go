package porcelain

import (
	"regexp"
	"strings"
	"unicode"
	"unicode/utf8"
)

// ShowMetadataArgs is commit.detail's first spawn, in the log walk's format so ParseLogRecord
// parses it.
func ShowMetadataArgs(sha string) []string {
	return []string{"show", "-s", "--decorate=full", "-z", "--format=" + LogFormat, sha, "--"}
}

const bodyAndSignatureFieldCount = 4

// bodyAndSignatureFormat is %G?/%GS/%(trailers)/%b, NUL-delimited: trailers and signer are
// attacker-controlled and can carry 0x1f; NUL never appears in a field.
const bodyAndSignatureFormat = "%G?%x00%GS%x00%(trailers:only=true,unfold=true)%x00%b"

// ShowBodyAndSignatureArgs is commit.detail's second spawn: a minimal `show` for signature, git's
// trailer block and raw body.
func ShowBodyAndSignatureArgs(sha string) []string {
	return []string{"show", "-s", "-z", "--format=" + bodyAndSignatureFormat, sha, "--"}
}

// SignatureStatus mirrors @kira/git-ipc's: `%G?`'s raw one-letter code.
type SignatureStatus string

// CommitSignature mirrors @kira/git-ipc's signature shape.
type CommitSignature struct {
	Status SignatureStatus `json:"status"`
	Signer string          `json:"signer"`
}

// CommitTrailer mirrors @kira/git-ipc's.
type CommitTrailer struct {
	Token string `json:"token"`
	Value string `json:"value"`
}

// CommitDetail is commit.detail's wire result, matching @kira/git-ipc; Files is in --name-status
// order.
type CommitDetail struct {
	SHA         string          `json:"sha"`
	Parents     []string        `json:"parents"`
	Author      CommitIdentity  `json:"author"`
	Committer   CommitIdentity  `json:"committer"`
	Subject     string          `json:"subject"`
	Body        string          `json:"body"`
	Trailers    []CommitTrailer `json:"trailers"`
	Signature   CommitSignature `json:"signature"`
	Decoration  []DecorationRef `json:"decoration"`
	ParentIndex int             `json:"parentIndex"`
	Files       []FileChange    `json:"files"`
}

// ParseTrailerBlock splits `%(trailers:only=true,unfold=true)` output into CommitTrailer rows,
// skipping blanks.
func ParseTrailerBlock(raw []byte) []CommitTrailer {
	var out []CommitTrailer
	for _, line := range strings.Split(string(raw), "\n") {
		if line == "" {
			continue
		}
		idx := strings.Index(line, ": ")
		if idx < 0 {
			// Malformed lines are kept as valueless trailers so every git line shows.
			out = append(out, CommitTrailer{Token: line})
			continue
		}
		out = append(out, CommitTrailer{Token: line[:idx], Value: line[idx+2:]})
	}
	return out
}

var trailerLineRe = regexp.MustCompile(`^[A-Za-z][A-Za-z0-9-]*:`)

func isFoldedContinuation(line string) bool {
	if line == "" {
		return false
	}
	r, _ := utf8.DecodeRuneInString(line)
	return unicode.IsSpace(r)
}

// SplitTrailerBlock drops `%b`'s trailer paragraph: the final paragraph iff every line is a trailer
// or folded continuation.
func SplitTrailerBlock(body string, trailers []CommitTrailer) string {
	if len(trailers) == 0 {
		return body
	}
	lines := strings.Split(body, "\n")
	end := len(lines)
	for end > 0 && strings.TrimSpace(lines[end-1]) == "" {
		end--
	}
	if end == 0 {
		return body
	}
	start := end
	for start > 0 && strings.TrimSpace(lines[start-1]) != "" {
		start--
	}
	paragraph := lines[start:end]
	for _, line := range paragraph {
		if !trailerLineRe.MatchString(line) && !isFoldedContinuation(line) {
			return body
		}
	}
	before := lines[:start]
	for len(before) > 0 && strings.TrimSpace(before[len(before)-1]) == "" {
		before = before[:len(before)-1]
	}
	return strings.Join(before, "\n")
}

// ParseShowBodyAndSignature parses the `-z` record: signature status/signer, trailers, and the body
// minus its trailer paragraph.
func ParseShowBodyAndSignature(raw []byte) (CommitSignature, []CommitTrailer, string, error) {
	fields, err := splitOneNULRecord(raw, bodyAndSignatureFieldCount)
	if err != nil {
		return CommitSignature{}, nil, "", err
	}
	sig := CommitSignature{Status: SignatureStatus(fields[0]), Signer: string(fields[1])}
	trailers := ParseTrailerBlock(fields[2])
	body := SplitTrailerBlock(string(fields[3]), trailers)
	return sig, trailers, body, nil
}
