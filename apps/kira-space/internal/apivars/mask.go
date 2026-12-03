package apivars

import (
	"net/url"
	"sort"
	"strings"
)

// Replacer builds a strings.Replacer over every distinct secret span substituted (nil if none). It can only
// over-mask a verbatim surface, not a re-encoded one: `used` carries UsedSecret.Rendered, the exact wire
// text, which is plaintext only without a pipeline (`{{token | base64}}` writes the base64 form). Masking
// plaintext would leave the credential in copyable surfaces. Entries sort by len(Rendered) descending: the
// earliest-listed pattern wins, so a shorter prefix must not shadow a longer form.
func Replacer(used []UsedSecret) *strings.Replacer {
	pairs := ReplacerPairs(used)
	if len(pairs) == 0 {
		return nil
	}
	return strings.NewReplacer(pairs...)
}

// ReplacerPairs is the argument list Replacer builds its strings.Replacer from, for callers that merge it
// with another pattern list into one replacer. Nil when there is nothing to mask.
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
		// url.QueryEscape rewrites space, + / = & % @ : and non-ASCII (most passwords and base64 tokens),
		// so a urlencoded body's wire text would carry the secret percent-encoded; add that form.
		if encoded := url.QueryEscape(u.Rendered); encoded != u.Rendered {
			pairs = append(pairs, encoded, u.Placeholder)
		}
		// A secret in a URL path segment is percent-encoded by url.PathEscape (space is %20, not +), a form
		// the QueryEscape pair misses; it leaked in FinalURL and the request line.
		if encoded := url.PathEscape(u.Rendered); encoded != u.Rendered {
			pairs = append(pairs, encoded, u.Placeholder)
		}
	}
	return pairs
}

// DistinctNames counts distinct Names in used — (e): Wire.MaskedSecrets means "how many secrets
// were masked", and two spellings of one secret (plain and piped) are still one secret.
func DistinctNames(used []UsedSecret) int {
	seen := make(map[string]bool, len(used))
	for _, u := range used {
		seen[u.Name] = true
	}
	return len(seen)
}
