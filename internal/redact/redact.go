// Package redact masks secrets in text shown or stored, and cuts it to a byte cap.
package redact

import (
	"bytes"
	"encoding/json"
	"regexp"
	"strings"
	"unicode/utf8"
)

const redacted = "***"

var (
	secretKey   = regexp.MustCompile(`(?i)extraheader|password|token|secret|authorization|credential`)
	urlUserinfo = regexp.MustCompile(`([a-zA-Z][a-zA-Z0-9+.-]*://)[^/\s@]+@`)
)

// Text masks URL credentials in free text.
func Text(s string) string {
	if !strings.Contains(s, "://") {
		return s
	}
	return urlUserinfo.ReplaceAllString(s, "${1}"+redacted+"@")
}

// Argv masks secrets in a git argv: URL userinfo, secret-keyed `-c`/`--config-env` values and
// `--password=` flags; input unmodified.
func Argv(argv []string) []string {
	out := make([]string, len(argv))
	for i, a := range argv {
		switch {
		case i > 0 && (argv[i-1] == "-c" || argv[i-1] == "--config-env"):
			out[i] = redactKeyValue(a)
		case strings.HasPrefix(a, "--config-env="):
			out[i] = "--config-env=" + redactKeyValue(strings.TrimPrefix(a, "--config-env="))
		case strings.HasPrefix(a, "-c") && len(a) > 2 && strings.Contains(a, "="):
			out[i] = "-c" + redactKeyValue(a[2:])
		case strings.HasPrefix(a, "--") && strings.Contains(a, "="):
			name, val, _ := strings.Cut(a, "=")
			if secretKey.MatchString(name) {
				out[i] = name + "=" + redacted
			} else {
				out[i] = name + "=" + Text(val)
			}
		default:
			out[i] = Text(a)
		}
	}
	return out
}

func redactKeyValue(kv string) string {
	key, val, ok := strings.Cut(kv, "=")
	if !ok {
		return Text(kv)
	}
	if secretKey.MatchString(key) {
		return key + "=" + redacted
	}
	return key + "=" + Text(val)
}

// JSON renders MCP tool arguments for display: secret-keyed values and URL credentials
// masked, `args` through Argv, truncated to maxBytes.
func JSON(raw []byte, maxBytes int) string {
	var v any
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.UseNumber()
	var s string
	if err := dec.Decode(&v); err != nil {
		s = Text(string(raw))
	} else {
		b, err := json.Marshal(redactValue("", v))
		if err != nil {
			s = Text(string(raw))
		} else {
			s = string(b)
		}
	}
	return Cut(s, maxBytes)
}

func redactValue(key string, v any) any {
	switch t := v.(type) {
	case map[string]any:
		for k, x := range t {
			if secretKey.MatchString(k) {
				if _, isStr := x.(string); isStr {
					t[k] = redacted
					continue
				}
			}
			t[k] = redactValue(k, x)
		}
		return t
	case []any:
		if key == "args" && allStrings(t) {
			strs := make([]string, len(t))
			for i, x := range t {
				strs[i] = x.(string)
			}
			red := Argv(strs)
			for i := range t {
				t[i] = red[i]
			}
			return t
		}
		for i, x := range t {
			t[i] = redactValue("", x)
		}
		return t
	case string:
		return Text(t)
	}
	return v
}

func allStrings(a []any) bool {
	for _, x := range a {
		if _, ok := x.(string); !ok {
			return false
		}
	}
	return true
}

// Cut cuts s to max bytes on a rune boundary plus an ellipsis.
func Cut(s string, max int) string {
	if len(s) <= max {
		return s
	}
	cut := max
	for cut > 0 && !utf8.RuneStart(s[cut]) {
		cut--
	}
	return s[:cut] + "…"
}
