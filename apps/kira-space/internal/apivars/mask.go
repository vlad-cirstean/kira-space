package apivars

import (
	"net/url"
	"sort"
	"strings"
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

// ReplacerPairs is Replacer's argument list, for callers merging it with another pattern list.
func ReplacerPairs(used []UsedSecret) []string {
	if len(used) == 0 {
		return nil
	}
	sorted := make([]UsedSecret, len(used))
	copy(sorted, used)
	sort.SliceStable(sorted, func(i, j int) bool { return len(sorted[i].Rendered) > len(sorted[j].Rendered) })

	pairs := make([]string, 0, len(sorted)*6)
	for _, u := range sorted {
		if u.Rendered == "" {
			continue
		}
		pairs = append(pairs, u.Rendered, u.Placeholder)
		// url.QueryEscape rewrites most passwords and tokens, so a urlencoded body carries the
		// secret percent-encoded.
		if encoded := url.QueryEscape(u.Rendered); encoded != u.Rendered {
			pairs = append(pairs, encoded, u.Placeholder)
		}
		// url.PathEscape differs (space is %20, not +); the secret leaked in FinalURL and the
		// request line.
		if encoded := url.PathEscape(u.Rendered); encoded != u.Rendered {
			pairs = append(pairs, encoded, u.Placeholder)
		}
	}
	return pairs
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
