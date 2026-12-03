package gitsearch

import (
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/dlclark/regexp2/v2"
)

// MinShaPrefix mirrors git-core's own MIN_SHA_PREFIX (search/query.ts) — git's own
// `rev-parse --disambiguate` floor (upstream probe 3): below it a hex query matches a large
// fraction of any repository and buries the real hits.
const MinShaPrefix = 4

const maxShaPrefix = 40

// Query is search.run's own SearchQueryParams, ported field for field — @kira/git-ipc's
// SearchQueryParams (contract.ts), the structural copy of git-core's SearchQuery minus `scope`.
type Query struct {
	Text          string
	CaseSensitive bool
	WholeWord     bool
	Regex         bool
}

// ErrInvalidPattern is Compile's answer for a pattern regexp2 rejects. The webview already compiled
// the same source with V8, so it is reachable only for syntax newer than regexp2 supports, or from
// a raw client sending a pattern neither engine compiles (e.g. an unbalanced group).
var ErrInvalidPattern = errors.New("gitsearch: invalid pattern")

// Matcher is Compile's own result — the one thing MatchFields runs. An empty-text Query compiles
// to a matcher that matches nothing: compileQuery's own "empty" branch never reaches a regex
// engine either, and building one from an empty needle would match everywhere rather than nowhere.
type Matcher struct {
	empty     bool
	re        *regexp2.Regexp
	shaPrefix string // "" means no sha-prefix arm; otherwise already lower-cased.
}

// Compile turns a wire SearchQueryParams into the one matcher this package runs. It compiles the
// pattern source compileQuery builds, with regexp2 in ECMAScript mode and without Unicode, which is
// JS RegExp without the `u` flag. Literal and regex mode take the same path.
func Compile(q Query) (*Matcher, error) {
	if q.Text == "" {
		return &Matcher{empty: true}, nil
	}

	shaPrefix := ""
	if isHexPrefixText(q.Text) {
		shaPrefix = strings.ToLower(q.Text)
	}

	opts := regexp2.ECMAScript
	if !q.CaseSensitive {
		opts |= regexp2.IgnoreCase
	}
	re, err := regexp2.Compile(patternSource(q), opts)
	if err != nil {
		return nil, fmt.Errorf("%w: %v", ErrInvalidPattern, err)
	}
	return &Matcher{re: re, shaPrefix: shaPrefix}, nil
}

// regexMetacharacters is query.ts's REGEX_METACHARACTERS.
const regexMetacharacters = `.*+?^${}()|[]\`

func escapeRegExp(text string) string {
	var b strings.Builder
	for i := 0; i < len(text); i++ {
		if strings.IndexByte(regexMetacharacters, text[i]) >= 0 {
			b.WriteByte('\\')
		}
		b.WriteByte(text[i])
	}
	return b.String()
}

func isASCIIWordByte(c byte) bool {
	return c == '_' || (c >= '0' && c <= '9') || (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z')
}

// patternSource is compileQuery's pattern source, ported literally. The first/last byte stands in
// for the first/last UTF-16 unit: a non-ASCII rune is non-word in both encodings.
func patternSource(q Query) string {
	src := q.Text
	if !q.Regex {
		src = escapeRegExp(src)
	}
	if !q.WholeWord {
		return src
	}
	lead, trail := `(?<!\w)`, `(?!\w)`
	if !q.Regex && isASCIIWordByte(q.Text[0]) {
		lead = `\b`
	}
	if !q.Regex && isASCIIWordByte(q.Text[len(q.Text)-1]) {
		trail = `\b`
	}
	return lead + "(?:" + src + ")" + trail
}

// isHexPrefixText mirrors query.ts's HEX_PREFIX test (`^[0-9a-fA-F]{4,40}$`) without a regex
// engine, as a plain byte scan.
func isHexPrefixText(text string) bool {
	n := len(text)
	if n < MinShaPrefix || n > maxShaPrefix {
		return false
	}
	for i := 0; i < n; i++ {
		c := text[i]
		if !((c >= '0' && c <= '9') || (c >= 'a' && c <= 'f') || (c >= 'A' && c <= 'F')) {
			return false
		}
	}
	return true
}

// matchText is the one predicate MatchFields runs per field. The error is a regexp2 match timeout
// or backtracking stack limit.
func (m *Matcher) matchText(s string) (bool, error) {
	if m.empty {
		return false, nil
	}
	return m.re.MatchString(s)
}

// setTimeout bounds each match; call before the matcher is shared.
func (m *Matcher) setTimeout(d time.Duration) {
	if m.re != nil {
		m.re.MatchTimeout = d
	}
}
