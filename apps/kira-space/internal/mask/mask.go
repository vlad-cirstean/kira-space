// Package mask implements PII masking: partial redaction of one cell's text plus an optional keyed
// correlation tag. Leaf package (stdlib and rivo/uniseg only); packages/shared/domain/mask.ts mirrors it
// function for function against one shared fixture set.
//
// Masking is not hashing: redacted characters are discarded, never inverted. The key only feeds the
// correlation tag, never which characters a redaction keeps (a side channel); the tag proves two equal
// real values masked alike, so a join survives.
package mask

import (
	"bytes"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/base32"
	"math"
	"regexp"
	"strconv"
	"strings"
	"unicode"

	"github.com/rivo/uniseg"
)

// Kind is one of the six PII classes this package masks.
type Kind string

const (
	KindName   Kind = "name"
	KindEmail  Kind = "email"
	KindText   Kind = "text"
	KindNumber Kind = "number"
	KindDate   Kind = "date"
	KindRedact Kind = "redact"
)

// Rule is one column's masking configuration, the stdlib mirror of model.MaskRuleFields; column
// matching happens a layer up, before Apply.
type Rule struct {
	Kind Kind
	// KeepHint keeps a small hint: name initials, email domain, date year; ignored for text, number, redact.
	KeepHint bool
	// Correlate emits the keyed correlation tag; Apply forces it off for KindNumber, since a bucket is
	// many-to-one and a tag on it would mislead.
	Correlate bool
}

// redactLiteral is the universal fall-through output and KindRedact's visible output.
const redactLiteral = "[redacted]"

// bullet is U+2022, not `*`, which reads as SQL or shell syntax to a model composing queries.
const bullet = "•"

// Masker holds one connection's correlation key; a nil or empty key means no rule correlates and Apply never tags.
type Masker struct{ key []byte }

// New returns a Masker over key (32 random bytes from internal/maskrules), or nil when no rule correlates.
func New(key []byte) *Masker { return &Masker{key: key} }

// Apply masks one non-NULL cell. Total: every (Rule, value) pair yields output; only the empty string
// maps to itself. Callers skip NULL cells.
func (m *Masker) Apply(r Rule, value string) string {
	if value == "" {
		return ""
	}
	visible := m.maskVisible(r, value)
	// Number rules never tag: enforced here too, so a hand-edited row cannot smuggle one through.
	if r.Kind == KindNumber || !r.Correlate || m == nil || len(m.key) == 0 {
		return visible
	}
	return visible + m.tag(value)
}

// MaskNullable applies Apply to a non-nil value and passes NULL through; masking NULL would invent a value.
func (m *Masker) MaskNullable(r Rule, value *string) *string {
	if value == nil {
		return nil
	}
	out := m.Apply(r, *value)
	return &out
}

func (m *Masker) maskVisible(r Rule, value string) string {
	switch r.Kind {
	case KindName:
		return maskName(value, r.KeepHint)
	case KindEmail:
		return maskEmail(value, r.KeepHint)
	case KindText:
		return maskText(value)
	case KindNumber:
		return maskNumber(value)
	case KindDate:
		return maskDate(value, r.KeepHint)
	case KindRedact:
		return redactLiteral
	default:
		return redactLiteral
	}
}

func maskName(value string, keepHint bool) string {
	words := strings.Fields(value)
	if len(words) == 0 {
		return redactLiteral
	}
	parts := make([]string, len(words))
	for i, w := range words {
		parts[i] = maskWord(w, keepHint)
	}
	return strings.Join(parts, " ")
}

// One walk: separate GraphemeClusterCount and FirstGraphemeClusterInString calls scan the first cluster twice.
func firstGraphemeAndCount(value string) (first string, count int) {
	state := -1
	for len(value) > 0 {
		var cluster string
		cluster, value, _, state = uniseg.FirstGraphemeClusterInString(value, state)
		if cluster == "" {
			break
		}
		if count == 0 {
			first = cluster
		}
		count++
	}
	return first, count
}

// maskWord's single-grapheme word always gets the all-bullet form: keepHint would echo it whole
// (TestApplyNeverEchoesOriginalText).
func maskWord(w string, keepHint bool) string {
	first, n := firstGraphemeAndCount(w)
	if n == 0 {
		return ""
	}
	if !keepHint || n == 1 {
		return strings.Repeat(bullet, n)
	}
	// Grow pre-sizes the one allocation: bullet is 3 bytes (U+2022), so output runs up to 3x the grapheme count.
	var b strings.Builder
	b.Grow(len(first) + len(bullet)*(n-1))
	b.WriteString(first)
	for i := 0; i < n-1; i++ {
		b.WriteString(bullet)
	}
	return b.String()
}

// maskEmail keeps the domain (whole when keepHint) and the local part's first grapheme plus length. No `@`
// falls back to maskName, an explicit exception to the redact fall-through.
func maskEmail(value string, keepHint bool) string {
	i := strings.LastIndexByte(value, '@')
	if i < 0 {
		return maskName(value, keepHint)
	}
	local, domain := value[:i], value[i+1:]
	if local == "" {
		// An empty local part reassembles as "" + "@" + domain: the input verbatim when keepHint.
		return redactLiteral
	}
	localMasked := maskWord(local, keepHint)
	domainMasked := domain
	if !keepHint {
		domainMasked = strings.Repeat(bullet, uniseg.GraphemeClusterCount(domain))
	}
	return localMasked + "@" + domainMasked
}

// maskText keeps only a bucketed length: a first character or exact length is itself a fingerprint.
func maskText(value string) string {
	n := boundedGraphemeCount(value, maskTextGraphemeCap)
	return bullet + bullet + bullet + " (text, " + lengthBucket(n) + " chars)"
}

// textBucketEdges are fixed, data-independent boundaries: a quantile bucket would leak the column distribution.
var textBucketEdges = []int{1, 8, 16, 32, 64, 128, 256, 512}

// maskTextGraphemeCap is the top edge: counts at or past it are the "512+" bucket, so counting stops there.
const maskTextGraphemeCap = 512

func boundedGraphemeCount(value string, limit int) int {
	n := 0
	state := -1
	for len(value) > 0 {
		var cluster string
		cluster, value, _, state = uniseg.FirstGraphemeClusterInString(value, state)
		if cluster == "" {
			break
		}
		n++
		if n >= limit {
			return n
		}
	}
	return n
}

// lengthBucket maps a grapheme count to its label ("1-8", "8-16", ..., "512+"). Unexported on purpose:
// exporting would invite callers to bypass Apply's dispatch.
func lengthBucket(n int) string {
	if n <= 0 {
		return "0"
	}
	for i := 1; i < len(textBucketEdges); i++ {
		if n < textBucketEdges[i] {
			return strconv.Itoa(textBucketEdges[i-1]) + "-" + strconv.Itoa(textBucketEdges[i])
		}
	}
	last := textBucketEdges[len(textBucketEdges)-1]
	return strconv.Itoa(last) + "+"
}

// maskNumber keeps the sign and a fixed decade range; unparseable input becomes redactLiteral, never an echo or a tag.
func maskNumber(value string) string {
	r, ok := decadeRange(value)
	if !ok {
		return redactLiteral
	}
	return r
}

var plainDecimalRE = regexp.MustCompile(`^[0-9]+(\.[0-9]+)?$`)

// Gate before ParseFloat, which also accepts `_` ("1_000") and hex floats that no driver emits and mask.ts
// rejects; otherwise Go buckets such a value and TS redacts it.
var numericAcceptRE = regexp.MustCompile(`^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$`)

// decadeRange formats the fixed power-of-ten bucket; ok is false when value is not a real number.
func decadeRange(value string) (string, bool) {
	trimmed := strings.TrimSpace(value)
	if !numericAcceptRE.MatchString(trimmed) {
		return "", false
	}
	v, err := strconv.ParseFloat(trimmed, 64)
	if err != nil || math.IsNaN(v) || math.IsInf(v, 0) {
		return "", false
	}
	if v == 0 {
		return "0", true
	}
	neg := v < 0
	absVal := v
	if neg {
		absVal = -v
	}
	absStr := trimmed
	if neg {
		absStr = strings.TrimPrefix(absStr, "-")
	} else {
		absStr = strings.TrimPrefix(absStr, "+")
	}
	k := decadeExponent(absStr, absVal)
	lower := pow10String(k)
	upper := pow10String(k + 1)
	if neg {
		return "(-" + upper + "--" + lower + "]", true
	}
	return "[" + lower + "-" + upper + ")", true
}

// Counts digits, not math.Log10: log10(100) can be 1.999999999999998, misfiling a boundary. The float
// fallback covers scientific notation only, where boundary exactness is not guaranteed.
func decadeExponent(absStr string, absVal float64) int {
	if plainDecimalRE.MatchString(absStr) {
		intPart, fracPart, hasDot := absStr, "", false
		if i := strings.IndexByte(absStr, '.'); i >= 0 {
			intPart, fracPart, hasDot = absStr[:i], absStr[i+1:], true
		}
		intPart = strings.TrimLeft(intPart, "0")
		if intPart != "" {
			return len(intPart) - 1
		}
		if hasDot {
			lead := 0
			for lead < len(fracPart) && fracPart[lead] == '0' {
				lead++
			}
			return -(lead + 1)
		}
	}
	return int(math.Floor(math.Log10(absVal)))
}

// pow10String renders 10^k exactly: float64 math.Pow10 cannot represent most negative powers and would
// print 0.1 as 0.09999999999999999.
func pow10String(k int) string {
	if k >= 0 {
		return "1" + strings.Repeat("0", k)
	}
	return "0." + strings.Repeat("0", -k-1) + "1"
}

var dateLeadingYearRE = regexp.MustCompile(`^\d{4}-\d{2}-\d{2}`)

// maskDate keeps the year when keepHint, masks every later digit and keeps separators so granularity stays visible.
func maskDate(value string, keepHint bool) string {
	if !dateLeadingYearRE.MatchString(value) {
		return maskText(value)
	}
	year := value[:4]
	if !keepHint {
		year = strings.Repeat(bullet, 4)
	}
	return year + destroyDigits(value[4:])
}

func destroyDigits(s string) string {
	var b strings.Builder
	b.Grow(len(s))
	for _, r := range s {
		if unicode.IsDigit(r) {
			b.WriteString(bullet)
		} else {
			b.WriteRune(r)
		}
	}
	return b.String()
}

// crockfordAlphabet excludes I, L, O, U so a tag never reads as a word or confuses 0/O when retyped.
const crockfordAlphabet = "0123456789ABCDEFGHJKMNPQRSTVWXYZ"

var crockfordEncoding = base32.NewEncoding(crockfordAlphabet).WithPadding(base32.NoPadding)

// tag computes "#" + crockfordBase32(HMAC-SHA256(key, value))[0:6].
func (m *Masker) tag(value string) string {
	h := hmac.New(sha256.New, m.key)
	h.Write([]byte(value))
	sum := h.Sum(nil)
	encoded := crockfordEncoding.EncodeToString(sum)
	if len(encoded) < 6 {
		// Unreachable (sum is 32 bytes); kept so a hash-size change cannot panic.
		return "#" + encoded
	}
	return "#" + encoded[:6]
}

// kindStrictness ranks kinds from most to least redacting, the conflict-folding order: redact > text > date > number > name > email.
var kindStrictness = map[Kind]int{
	KindRedact: 0,
	KindText:   1,
	KindDate:   2,
	KindNumber: 3,
	KindName:   4,
	KindEmail:  5,
}

// Stricter returns the stricter of a, b: the lower-ranked kind wins and KeepHint and Correlate fold to
// false, so ambiguous rules never resolve to the more permissive option.
func Stricter(a, b Rule) Rule {
	ra, ok := kindStrictness[a.Kind]
	if !ok {
		ra = kindStrictness[KindRedact]
	}
	rb, ok := kindStrictness[b.Kind]
	if !ok {
		rb = kindStrictness[KindRedact]
	}
	kind := a.Kind
	if rb < ra {
		kind = b.Kind
	}
	return Rule{
		Kind:      kind,
		KeepHint:  a.KeepHint && b.KeepHint,
		Correlate: a.Correlate && b.Correlate,
	}
}

// Set is one connection's resolved masking state: the folded rule per lowercased column name, plus the Masker.
type Set struct {
	Masker *Masker
	// Rules maps a lowercased column name to its folded rule; matching ignores table_name.
	Rules map[string]Rule
}

// Empty reports whether this Set carries no rules at all.
func (s Set) Empty() bool { return len(s.Rules) == 0 }

// Equal reports whether o carries the same rules and correlation key.
func (s Set) Equal(o Set) bool {
	if len(s.Rules) != len(o.Rules) {
		return false
	}
	for col, r := range s.Rules {
		if or, ok := o.Rules[col]; !ok || or != r {
			return false
		}
	}
	return bytes.Equal(s.Masker.keyBytes(), o.Masker.keyBytes())
}

func (m *Masker) keyBytes() []byte {
	if m == nil {
		return nil
	}
	return m.key
}

// RuleFor looks up column case-insensitively.
func (s Set) RuleFor(column string) (Rule, bool) {
	if len(s.Rules) == 0 {
		return Rule{}, false
	}
	r, ok := s.Rules[strings.ToLower(column)]
	return r, ok
}

// ApplyColumn masks value when a rule matches column (matched=true), else returns it unchanged; NULL passes
// through via MaskNullable.
func (s Set) ApplyColumn(column string, value *string) (out *string, matched bool) {
	if value == nil {
		return nil, false
	}
	r, ok := s.RuleFor(column)
	if !ok {
		return value, false
	}
	masker := s.Masker
	if masker == nil {
		masker = New(nil)
	}
	return masker.MaskNullable(r, value), true
}
