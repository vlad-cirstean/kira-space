package hostplace

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"path"
	"path/filepath"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// wrapChars are the quote marks a shell word may be wrapped in.
const wrapChars = "'\""

// settingsFlag finds the `--settings <path>` of a launch command; the path is shell-quoted.
var settingsFlag = regexp.MustCompile(`--settings\s+('[^']*'|"[^"]*"|\S+)`)

// ship copies the hook settings of a launch, and the scripts they run, into the host under
// <work>/.kira/<terminal>/ and returns the command naming the host copies. Scripts run through
// `sh`, since the runner's file ops keep no mode bit.
func ship(ctx context.Context, cl *client.Client, work string, roots []string, terminalID, command string) (string, error) {
	m := settingsFlag.FindStringSubmatchIndex(command)
	if m == nil {
		return shipPaths(ctx, cl, work, roots, terminalID, command)
	}
	local := strings.Trim(command[m[2]:m[3]], wrapChars)
	raw, err := fileservice.Host().ReadFile(local)
	if err != nil {
		return "", fmt.Errorf("read hook settings: %w", err)
	}
	var doc any
	if err := json.Unmarshal(raw, &doc); err != nil {
		return "", fmt.Errorf("decode hook settings: %w", err)
	}
	dir := path.Join(work, ".kira", terminalID)
	files := cl.Files(dir)
	var werr error
	doc = mapStrings(doc, func(s string) string {
		t := strings.Trim(s, wrapChars)
		st, err := fileservice.Host().Stat(t)
		if !filepath.IsAbs(t) || err != nil || !st.Mode.IsRegular() || !under(roots, t) || werr != nil {
			return s
		}
		b, err := fileservice.Host().ReadFile(t)
		if err != nil {
			werr = fmt.Errorf("read %s: %w", filepath.Base(t), err)
			return s
		}
		name := shippedName(t)
		if _, err := files.Write(ctx, name, b, nil); err != nil {
			werr = fmt.Errorf("ship %s: %w", name, err)
			return s
		}
		return "sh " + loginshell.Quote(path.Join(dir, name))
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
	return shipPaths(ctx, cl, work, roots, terminalID, command[:m[2]]+loginshell.Quote(path.Join(dir, "settings.json"))+command[m[3]:])
}

// shippedName is the file name a local file takes in the host: its base name behind a short hash of
// the full path, so two files of one base name in different folders never overwrite each other.
func shippedName(local string) string {
	sum := sha256.Sum256([]byte(local))
	return hex.EncodeToString(sum[:4]) + "-" + filepath.Base(local)
}

// unship removes what ship copied for terminalID: a session that ended leaves no tokens in the
// host. A launch that shipped nothing has no folder.
func unship(ctx context.Context, cl *client.Client, work, terminalID string) error {
	err := cl.Files(path.Join(work, ".kira")).Remove(ctx, terminalID)
	var pe *proto.Error
	if errors.As(err, &pe) && pe.Code == proto.CodeNotExist {
		return nil
	}
	return err
}

// cmdPath finds a quoted or bare absolute path in a launch command.
var cmdPath = regexp.MustCompile(`'(/[^']+)'|(?:^|\s)(/[^\s'"]+)`)

// shipPaths copies the files under roots that a launch command names (the MCP config, say) into
// the host and returns the command with the host paths. Other paths, such as the agent binary,
// are left to the host's own.
func shipPaths(ctx context.Context, cl *client.Client, work string, roots []string, terminalID, command string) (string, error) {
	dir := path.Join(work, ".kira", terminalID)
	files := cl.Files(dir)
	var werr error
	out := cmdPath.ReplaceAllStringFunc(command, func(m string) string {
		p := strings.TrimSpace(strings.Trim(strings.TrimSpace(m), wrapChars))
		st, err := fileservice.Host().Stat(p)
		if werr != nil || err != nil || !st.Mode.IsRegular() || !under(roots, p) {
			return m
		}
		b, err := fileservice.Host().ReadFile(p)
		if err != nil {
			werr = fmt.Errorf("read %s: %w", filepath.Base(p), err)
			return m
		}
		name := shippedName(p)
		if _, err := files.Write(ctx, name, b, nil); err != nil {
			werr = fmt.Errorf("ship %s: %w", name, err)
			return m
		}
		lead := m[:len(m)-len(strings.TrimLeft(m, " \t\n"))]
		return lead + loginshell.Quote(path.Join(dir, name))
	})
	return out, werr
}

func under(roots []string, p string) bool {
	for _, r := range roots {
		if rel, err := filepath.Rel(r, p); err == nil && !strings.HasPrefix(rel, "..") {
			return true
		}
	}
	return false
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
