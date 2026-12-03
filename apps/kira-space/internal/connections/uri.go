package connections

import (
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// userinfoPassword returns uri's decoded userinfo password, nil without "://", userinfo or ':';
// string surgery, not a URL round trip.
func userinfoPassword(uri string) *string {
	authorityStart, end, ok := findAuthority(uri)
	if !ok {
		return nil
	}
	authority := uri[authorityStart:end]
	at := strings.LastIndex(authority, "@")
	if at < 0 {
		return nil
	}
	userinfo := authority[:at]
	colon := strings.IndexByte(userinfo, ':')
	if colon < 0 {
		return nil
	}
	plain := model.DecodeURIComponent(userinfo[colon+1:])
	return &plain
}

// foldPassword puts the password into the userinfo unless the URI already carries a non-empty one.
func foldPassword(uri string, password *string) string {
	if pw := userinfoPassword(uri); pw != nil && *pw != "" {
		return uri
	}
	return injectURIPassword(uri, password)
}

// queryRange returns the bounds of uri's query (after "?", before "#"); ok is false when none.
func queryRange(uri string) (start, end int, ok bool) {
	_, authorityEnd, found := findAuthority(uri)
	if !found {
		return 0, 0, false
	}
	q := strings.IndexByte(uri[authorityEnd:], '?')
	if q < 0 {
		return 0, 0, false
	}
	start = authorityEnd + q + 1
	end = len(uri)
	if h := strings.IndexByte(uri[start:], '#'); h >= 0 {
		end = start + h
	}
	return start, end, true
}

// uriQueryOptions returns uri's query pairs as options, decoded like URLSearchParams (last value
// wins).
func uriQueryOptions(uri string) map[string]any {
	out := map[string]any{}
	start, end, ok := queryRange(uri)
	if !ok {
		return out
	}
	for _, pair := range strings.Split(uri[start:end], "&") {
		if pair == "" {
			continue
		}
		key, raw, _ := strings.Cut(pair, "=")
		value, err := url.QueryUnescape(raw)
		if err != nil {
			value = raw
		}
		k, err := url.QueryUnescape(key)
		if err != nil {
			k = key
		}
		out[k] = value
	}
	return out
}

// injectURIPassword puts password into the userinfo, encodeURIComponent-encoded; nil, empty or no
// "://" is a no-op.
func injectURIPassword(uri string, password *string) string {
	if password == nil || *password == "" {
		return uri
	}
	authorityStart, end, ok := findAuthority(uri)
	if !ok {
		return uri
	}
	authority := uri[authorityStart:end]

	var user, host string
	if at := strings.LastIndex(authority, "@"); at >= 0 {
		userinfo := authority[:at]
		host = authority[at+1:]
		if colon := strings.IndexByte(userinfo, ':'); colon >= 0 {
			user = userinfo[:colon]
		} else {
			user = userinfo
		}
	} else {
		host = authority
	}

	newAuthority := user + ":" + model.EncodeURIComponent(*password) + "@" + host
	return uri[:authorityStart] + newAuthority + uri[end:]
}

// findAuthority locates the authority (between "://" and the first /, ? or #, or the end); ok is
// false without "://".
func findAuthority(uri string) (start, end int, ok bool) {
	idx := strings.Index(uri, "://")
	if idx < 0 {
		return 0, 0, false
	}
	start = idx + 3
	end = len(uri)
	if i := strings.IndexAny(uri[start:], "/?#"); i >= 0 {
		end = start + i
	}
	return start, end, true
}

// uriHasAmbiguousPassword detects a password with a raw /, ? or #, which findAuthority cuts at:
// "postgres://u:pa/ss@h/db" yields "u:pa", and foldPassword would add a second. Heuristic: an '@'
// follows the delimiter, the segment before has no '@' and a ':' outside an IPv6 host, and the text
// after ':' is not all digits. Percent-encoded passwords are never flagged.
func uriHasAmbiguousPassword(uri string) bool {
	idx := strings.Index(uri, "://")
	if idx < 0 {
		return false
	}
	rest := uri[idx+3:]
	delim := strings.IndexAny(rest, "/?#")
	if delim < 0 {
		return false
	}
	before, after := rest[:delim], rest[delim:]
	if !strings.Contains(after, "@") {
		return false
	}
	if strings.Contains(before, "@") {
		return false
	}
	offset := 0
	if strings.HasPrefix(before, "[") {
		if end := strings.IndexByte(before, ']'); end >= 0 {
			offset = end + 1
		}
	}
	colon := strings.IndexByte(before[offset:], ':')
	if colon < 0 {
		return false
	}
	return !isAllDigits(before[offset+colon+1:])
}

// isAllDigits reports a non-empty digit string (a port); an all-digit password is an accepted rare
// false negative.
func isAllDigits(s string) bool {
	if s == "" {
		return false
	}
	for i := 0; i < len(s); i++ {
		if s[i] < '0' || s[i] > '9' {
			return false
		}
	}
	return true
}

// encodeURIComponent/decodeURIComponent live in internal/storage/model (model/uriescape.go),
// shared with internal/tree's DecodePath — see that file's doc comment for why.
