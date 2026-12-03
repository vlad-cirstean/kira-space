package gitsearch

import (
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/dlclark/regexp2/v2"
)

// MinShaPrefix is git's `rev-parse --disambiguate` floor; shorter hex matches too much.
const MinShaPrefix = 4

const maxShaPrefix = 40

// Query is search.run's SearchQueryParams, minus `scope`.
type Query struct {
	Text          string
	CaseSensitive bool
	WholeWord     bool
	Regex         bool
}

// ErrInvalidPattern: regexp2 rejects a pattern V8 accepted, or a raw client sent a bad one.
var ErrInvalidPattern = errors.New("gitsearch: invalid pattern")

// Matcher is Compile's result; an empty-text Query matches nothing.
type Matcher struct {
	empty     bool
	re        *regexp2.Regexp
	shaPrefix string // no sha-prefix arm if ""; else lower-cased
}

// Compile builds the matcher from a wire SearchQueryParams.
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

// patternSource ports compileQuery literally; the first/last byte stands for the UTF-16 unit, as
// non-ASCII runes are non-word in both.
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

// isHexPrefixText mirrors the frontend's HEX_PREFIX test (`^[0-9a-fA-F]{4,40}$`) as a plain byte
// scan.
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

// matchText is MatchFields' per-field predicate; its error is a regexp2 timeout or backtrack limit.
func (m *Matcher) matchText(s string) (bool, error) {
	if m.empty {
		return false, nil
	}
	return m.re.MatchString(s)
}

// setTimeout bounds each match; call before sharing the matcher.
func (m *Matcher) setTimeout(d time.Duration) {
	if m.re != nil {
		m.re.MatchTimeout = d
	}
}
