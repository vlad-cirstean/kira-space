package githost

import "strings"

// LinkForms is optional: a provider that rewrites its own shorthand and alternate spellings of a
// link to canonical https.
type LinkForms interface {
	// ExpandLink returns the canonical https link for s; true when s is one of its forms.
	ExpandLink(s string) (string, bool)
}

// NormalizeLink rewrites pasted link text to one canonical spelling: trimmed, one surrounding
// angle-bracket pair dropped, provider forms expanded, http upgraded to https, host lower-cased.
// Pure and offline. Text that is not an https link comes back trimmed and otherwise unchanged.
func (r *Registry) NormalizeLink(raw string) string {
	s := strings.TrimSpace(raw)
	if n := len(s); n >= 2 && s[0] == '<' && s[n-1] == '>' {
		s = strings.TrimSpace(s[1 : n-1])
	}
	for _, p := range r.All() {
		if lf, ok := p.(LinkForms); ok {
			if out, hit := lf.ExpandLink(s); hit {
				s = out
				break
			}
		}
	}
	if len(s) > len("http://") && strings.EqualFold(s[:len("http://")], "http://") {
		s = "https://" + s[len("http://"):]
	}
	rest, ok := strings.CutPrefix(s, "https://")
	if !ok {
		return s
	}
	end := strings.IndexAny(rest, "/?#")
	if end < 0 {
		end = len(rest)
	}
	return "https://" + strings.ToLower(rest[:end]) + rest[end:]
}
