package hostplace

import (
	"context"
	"encoding/json"
	"fmt"
	"os"
	"path"
	"path/filepath"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/internal/runner/client"
)

// settingsFlag finds the `--settings <path>` of a launch command; the path is shell-quoted.
var settingsFlag = regexp.MustCompile(`--settings\s+('[^']*'|"[^"]*"|\S+)`)

// ship copies the hook settings of a launch, and the scripts they run, into the host under
// <work>/.kira/<terminal>/ and returns the command naming the host copies. Scripts run through
// `sh`, since the runner's file ops keep no mode bit.
func ship(ctx context.Context, cl *client.Client, terminalID, command string) (string, error) {
	m := settingsFlag.FindStringSubmatchIndex(command)
	if m == nil {
		return command, nil // nothing to ship
	}
	local := unquote(command[m[2]:m[3]])
	raw, err := os.ReadFile(local)
	if err != nil {
		return "", fmt.Errorf("read hook settings: %w", err)
	}
	var doc any
	if err := json.Unmarshal(raw, &doc); err != nil {
		return "", fmt.Errorf("decode hook settings: %w", err)
	}
	dir := path.Join(WorkRoot, ".kira", terminalID)
	files := cl.Files(dir)
	var werr error
	doc = mapStrings(doc, func(s string) string {
		t := unquote(s)
		st, err := os.Stat(t)
		if !filepath.IsAbs(t) || err != nil || !st.Mode().IsRegular() || werr != nil {
			return s
		}
		b, err := os.ReadFile(t)
		if err != nil {
			werr = fmt.Errorf("read %s: %w", filepath.Base(t), err)
			return s
		}
		name := filepath.Base(t)
		if _, err := files.Write(ctx, name, b, nil); err != nil {
			werr = fmt.Errorf("ship %s: %w", name, err)
			return s
		}
		return "sh " + shellQuote(path.Join(dir, name))
	})
	if werr != nil {
		return "", werr
	}
	out, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return "", err
	}
	if _, err := files.Write(ctx, "settings.json", out, nil); err != nil {
		return "", fmt.Errorf("ship settings: %w", err)
	}
	return command[:m[2]] + shellQuote(path.Join(dir, "settings.json")) + command[m[3]:], nil
}

// mapStrings rebuilds v with fn applied to every string value.
func mapStrings(v any, fn func(string) string) any {
	switch x := v.(type) {
	case string:
		return fn(x)
	case []any:
		for i := range x {
			x[i] = mapStrings(x[i], fn)
		}
	case map[string]any:
		for k := range x {
			x[k] = mapStrings(x[k], fn)
		}
	}
	return v
}

func unquote(s string) string {
	if len(s) >= 2 && (s[0] == '\'' && s[len(s)-1] == '\'' || s[0] == '"' && s[len(s)-1] == '"') {
		return s[1 : len(s)-1]
	}
	return s
}

func shellQuote(s string) string { return "'" + strings.ReplaceAll(s, "'", `'\''`) + "'" }
