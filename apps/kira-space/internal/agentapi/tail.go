package agentapi

import "strings"

// TailLines keeps the last whole lines of s within n bytes and drops a partial first line. The bool says s was cut.
func TailLines(s string, n int) (string, bool) {
	if len(s) <= n {
		return s, false
	}
	cut := s[len(s)-n:]
	if s[len(s)-n-1] != '\n' {
		i := strings.IndexByte(cut, '\n')
		if i < 0 {
			return "", true
		}
		cut = cut[i+1:]
	}
	return cut, true
}
