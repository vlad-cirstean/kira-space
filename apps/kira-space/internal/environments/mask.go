package environments

import (
	"net/url"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
)

// Replacer masks each secret's Rendered wire text, not its plaintext: a pipeline (`| base64`)
// re-encodes it, so plaintext masking leaks it. Longest first so a shorter prefix cannot shadow a
// longer form; nil if none.
func Replacer(used []UsedSecret) *strings.Replacer {
	pairs := ReplacerPairs(used)
	if len(pairs) == 0 {
		return nil
	}
	return strings.NewReplacer(pairs...)
}

// ReplacerPairs maps every echo spelling of each secret's Rendered wire text to its Placeholder,
// longest first: keptvars.Spellings plus the query and path escapes at any length (a urlencoded
// body or URL path carries even a short secret percent-encoded).
func ReplacerPairs(used []UsedSecret) []string {
	var pairs, derived []string
	for _, u := range used {
		if u.Rendered == "" {
			continue
		}
		// Rendered texts go first: on an equal-length tie the earlier pair wins, and a piped
		// secret's Rendered must beat another entry's base64 spelling of the same text.
		pairs = append(pairs, u.Rendered, u.Placeholder)
		forms := keptvars.Spellings(u.Rendered)
		for _, f := range []string{url.QueryEscape(u.Rendered), url.PathEscape(u.Rendered)} {
			if !slices.Contains(forms, f) {
				forms = append(forms, f)
			}
		}
		for _, f := range forms[1:] {
			derived = append(derived, f, u.Placeholder)
		}
	}
	return keptvars.SortPairs(pairs, derived)
}

// DistinctNames counts distinct Names, so a secret used plain and piped counts once in
// MaskedSecrets.
func DistinctNames(used []UsedSecret) int {
	seen := make(map[string]bool, len(used))
	for _, u := range used {
		seen[u.Name] = true
	}
	return len(seen)
}
