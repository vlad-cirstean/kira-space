package adeflow

import (
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/internal/configfs"
)

// ErrInvalid marks a caller mistake (bad file name, invalid file); maps to E_BAD_REQUEST.
var ErrInvalid = configfs.ErrInvalid

// ErrConflict marks a save built on since-changed file text; maps to E_CONFLICT.
var ErrConflict = configfs.ErrConflict

func invalidf(format string, args ...any) error {
	return fmt.Errorf("%w: %s", ErrInvalid, fmt.Sprintf(format, args...))
}

const (
	maxYamlBytes = configfs.MaxFileBytes
	maxStem      = 60
)

var fileNamePattern = regexp.MustCompile(`^[a-z0-9][a-z0-9_-]*\.yaml$`)

var slugStrip = regexp.MustCompile(`[^a-z0-9]+`)

func slug(s, fallback string) string {
	out := strings.Trim(slugStrip.ReplaceAllString(strings.ToLower(s), "-"), "-")
	if len(out) > 60 {
		out = strings.Trim(out[:60], "-")
	}
	if out == "" {
		return fallback
	}
	return out
}

func yamlErrLineOf(err error) int {
	if m := yamlErrLine.FindStringSubmatch(err.Error()); m != nil {
		n := 0
		fmt.Sscanf(m[1], "%d", &n)
		return n
	}
	return 0
}

func stemWithSuffix(base string, n int) string {
	if n < 2 {
		return base
	}
	suffix := "-" + strconv.Itoa(n)
	if len(base)+len(suffix) > maxStem {
		base = strings.Trim(base[:maxStem-len(suffix)], "-")
	}
	return base + suffix
}

// freeStem returns base, else base-2, base-3 ... capped at maxStem, for the first stem free.
func freeStem(base string, taken func(stem string) bool) string {
	for n := 1; ; n++ {
		if s := stemWithSuffix(base, n); !taken(s) {
			return s
		}
	}
}

func find(m *yaml.Node, key string) (int, *yaml.Node) {
	if at := configfs.MapIndex(m, key); at >= 0 {
		return at - 1, m.Content[at]
	}
	return -1, nil
}

func put(m *yaml.Node, key string, v *yaml.Node, order []string) {
	if i, _ := find(m, key); i >= 0 {
		configfs.SetKey(m, key, v)
		return
	}
	at := 0
	for _, k := range order {
		if k == key {
			break
		}
		if i, _ := find(m, k); i >= 0 {
			at = i + 2
		}
	}
	kn := &yaml.Node{Kind: yaml.ScalarNode, Tag: "!!str", Value: key}
	m.Content = append(m.Content, nil, nil)
	copy(m.Content[at+2:], m.Content[at:])
	m.Content[at], m.Content[at+1] = kn, v
}

func dropKeys(m *yaml.Node, keys ...string) {
	for _, k := range keys {
		configfs.RemoveKey(m, k)
	}
}

func itemID(n *yaml.Node) string {
	if n.Kind != yaml.MappingNode {
		return ""
	}
	if _, v := find(n, "id"); v != nil {
		return strings.TrimSpace(v.Value)
	}
	if _, v := find(n, "step"); v != nil { // a reference without id
		return strings.TrimSpace(v.Value)
	}
	return ""
}
