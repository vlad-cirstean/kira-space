package apivars

import (
	"encoding/base64"
	"errors"
	"net/url"
	"strings"
	"unicode/utf8"

	"golang.org/x/text/cases"
	"golang.org/x/text/language"
)

// Go twin of api-core's transforms.ts: the closed six-transform vocabulary of `{{name | transform}}`.
// packages/api-core/test/go-ts-api-parity.spec.ts reads transformNames as text (extractGoStringSet), so
// keep it a `map[string]bool` literal with one `"name": true` per line.
var transformNames = map[string]bool{
	"base64":       true,
	"base64decode": true,
	"upper":        true,
	"lower":        true,
	"urlencode":    true,
	"urldecode":    true,
}

// IsTransformName reports whether name is one of the six closed-vocabulary transforms.
func IsTransformName(name string) bool {
	return transformNames[name]
}

// upperCaser/lowerCaser use golang.org/x/text/cases with the undetermined-language tag: Unicode default
// case mapping (ß -> SS, "fi" ligature -> "FI") as ECMAScript does; strings.ToUpper leaves them untouched.
var (
	upperCaser = cases.Upper(language.Und)
	lowerCaser = cases.Lower(language.Und)
)

// forgivingBase64Decode mirrors WHATWG forgiving-base64 (atob): strip ASCII whitespace; only if the length
// is a multiple of 4 strip up to 2 trailing '='; length 1 mod 4 is rejected; any remaining '=' is rejected.
// Padding up to a multiple of 4 accepted "YQ=" that atob rejects, so stage 1 (TS) and stage 2 (Go)
// disagreed.
func forgivingBase64Decode(s string) ([]byte, error) {
	var b strings.Builder
	b.Grow(len(s))
	for _, r := range s {
		switch r {
		case ' ', '\t', '\n', '\f', '\r':
			continue
		}
		b.WriteRune(r)
	}
	stripped := b.String()
	if len(stripped)%4 == 0 {
		trimmed := strings.TrimRight(stripped, "=")
		if len(stripped)-len(trimmed) > 2 {
			return nil, errors.New("apivars: invalid base64 padding")
		}
		stripped = trimmed
	}
	if len(stripped)%4 == 1 {
		return nil, errors.New("apivars: invalid base64 length")
	}
	if strings.ContainsRune(stripped, '=') {
		return nil, errors.New("apivars: invalid base64 padding")
	}
	return base64.RawStdEncoding.DecodeString(stripped)
}

// applyTransform is one ApplyPipeline step. base64/base64decode use standard padded base64; base64decode
// and urldecode also require valid UTF-8 (TS's fatal TextDecoder and decodeURIComponent throw;
// url.QueryUnescape alone returns invalid UTF-8 for `%FF`). upper/lower never fail. urlencode/urldecode are
// url.QueryEscape/QueryUnescape.
func applyTransform(name, s string) (string, bool) {
	switch name {
	case "base64":
		return base64.StdEncoding.EncodeToString([]byte(s)), true
	case "base64decode":
		decoded, err := forgivingBase64Decode(s)
		if err != nil || !utf8.Valid(decoded) {
			return "", false
		}
		return string(decoded), true
	case "upper":
		return upperCaser.String(s), true
	case "lower":
		return lowerCaser.String(s), true
	case "urlencode":
		return url.QueryEscape(s), true
	case "urldecode":
		decoded, err := url.QueryUnescape(s)
		if err != nil || !utf8.ValidString(decoded) {
			return "", false
		}
		return decoded, true
	default:
		return "", false
	}
}

// ApplyPipeline applies transforms left to right, returning ok=false at the first failure (nothing emitted
// half-transformed). An empty pipeline returns value unchanged. An unrecognised name fails instead of
// panicking, so an unvalidated pipeline fails safe.
func ApplyPipeline(pipeline []string, value string) (string, bool) {
	out := value
	for _, name := range pipeline {
		applied, ok := applyTransform(name, out)
		if !ok {
			return "", false
		}
		out = applied
	}
	return out, true
}
