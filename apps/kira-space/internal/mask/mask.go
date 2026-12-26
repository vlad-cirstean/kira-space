// Package mask implements PII masking: partial redaction of a cell's text plus an optional keyed
// correlation tag. Leaf package; packages/shared/domain/mask.ts mirrors it against shared fixtures.
// Masking is not hashing: redacted characters are discarded, never inverted. The key feeds only the
// correlation tag, never which characters a redaction keeps (a side channel); equal real values get
// equal tags, so a join survives.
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

// Applies reports whether masking exists for a connection kind.
func Applies(kind string) bool {
	switch kind {
	case "postgres", "mysql", "mariadb", "sqlite", "clickhouse", "mongodb":
		return true
	}
	return false
}

// Rule is one column's masking configuration, the stdlib mirror of model.MaskRuleFields; column
// matching happens above Apply.
type Rule struct {
	Kind Kind
	// KeepHint keeps initials, email domain or date year; ignored for text, number, redact.
	KeepHint bool
	// Correlate emits the keyed tag; forced off for KindNumber, a many-to-one bucket a tag would
	// mislead.
	Correlate bool
}

// redactLiteral is the universal fall-through output and KindRedact's visible output.
const redactLiteral = "[redacted]"

// bullet is U+2022, not `*`, which a model reads as SQL or shell syntax.
const bullet = "•"

// Masker holds one connection's correlation key; a nil or empty key means Apply never tags.
type Masker struct{ key []byte }

// New returns a Masker over key (32 random bytes), nil when no rule correlates.
func New(key []byte) *Masker { return &Masker{key: key} }

// Apply masks one non-NULL cell; total: every (Rule, value) yields output, only "" maps to itself.
func (m *Masker) Apply(r Rule, value string) string {
	if value == "" {
		return ""
	}
	visible := m.maskVisible(r, value)
	// Number rules never tag, enforced here too so a hand-edited row cannot smuggle one.
	if r.Kind == KindNumber || !r.Correlate || m == nil || len(m.key) == 0 {
		return visible
	}
	return visible + m.tag(value)
}

// MaskNullable applies Apply to a non-nil value and passes NULL through.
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

// One walk: two separate calls would scan the first cluster twice.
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
	// Grow pre-sizes the one allocation: bullet is 3 bytes, so output is up to 3x the grapheme
	// count.
	var b strings.Builder
	b.Grow(len(first) + len(bullet)*(n-1))
	b.WriteString(first)
	for i := 0; i < n-1; i++ {
		b.WriteString(bullet)
	}
	return b.String()
}

// maskEmail keeps the domain (whole with keepHint), the local part's first grapheme and its length;
// no `@` falls back to maskName.
func maskEmail(value string, keepHint bool) string {
	i := strings.LastIndexByte(value, '@')
	if i < 0 {
		return maskName(value, keepHint)
	}
	local, domain := value[:i], value[i+1:]
	if local == "" {
		// An empty local part reassembles to the input verbatim when keepHint.
		return redactLiteral
	}
	localMasked := maskWord(local, keepHint)
	domainMasked := domain
	if !keepHint {
		domainMasked = strings.Repeat(bullet, uniseg.GraphemeClusterCount(domain))
	}
	return localMasked + "@" + domainMasked
}

// maskText keeps only a bucketed length: a first character or exact length is a fingerprint.
func maskText(value string) string {
	n := boundedGraphemeCount(value, maskTextGraphemeCap)
	return bullet + bullet + bullet + " (text, " + lengthBucket(n) + " chars)"
}

// textBucketEdges are fixed, data-independent: a quantile bucket would leak the column
// distribution.
var textBucketEdges = []int{1, 8, 16, 32, 64, 128, 256, 512}

// maskTextGraphemeCap is the top edge: counts at or past it are "512+", so counting stops.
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

// lengthBucket maps a grapheme count to its label ("1-8", ..., "512+"); unexported so callers
// cannot bypass Apply's dispatch.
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

// maskNumber keeps the sign and a fixed decade range; unparseable input becomes redactLiteral,
// never an echo.
func maskNumber(value string) string {
	r, ok := decadeRange(value)
	if !ok {
		return redactLiteral
	}
	return r
}

var plainDecimalRE = regexp.MustCompile(`^[0-9]+(\.[0-9]+)?$`)

// Gate before ParseFloat, which also takes `_` ("1_000") and hex floats no driver emits and mask.ts
// rejects; else Go buckets what TS redacts.
var numericAcceptRE = regexp.MustCompile(`^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$`)

// decadeRange formats the fixed power-of-ten bucket; ok is false for a non-number.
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

// Counts digits, not math.Log10 (log10(100) can be 1.999999999999998, misfiling a boundary); the
// float fallback covers scientific notation only.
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

// pow10String renders 10^k exactly: float64 math.Pow10 would print 0.1 as 0.09999999999999999.
func pow10String(k int) string {
	if k >= 0 {
		return "1" + strings.Repeat("0", k)
	}
	return "0." + strings.Repeat("0", -k-1) + "1"
}

var dateLeadingYearRE = regexp.MustCompile(`^\d{4}-\d{2}-\d{2}`)

// maskDate keeps the year with keepHint, masks every later digit and keeps separators.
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

// crockfordAlphabet excludes I, L, O, U so a tag never reads as a word or confuses 0/O.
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

// kindStrictness ranks kinds most to least redacting, the conflict-folding order.
var kindStrictness = map[Kind]int{
	KindRedact: 0,
	KindText:   1,
	KindDate:   2,
	KindNumber: 3,
	KindName:   4,
	KindEmail:  5,
}

// Stricter picks the lower-ranked kind; KeepHint and Correlate stay true only when both inputs are,
// so ambiguity never resolves to the more permissive option.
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

// Set is one connection's resolved masking state: folded rule per lowercased column, plus the
// Masker.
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

// ApplyColumn masks value by the column's rule (matched=true) or returns it unchanged.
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
