package hooks

import (
	"encoding/json"
	"fmt"
	"strings"
)

// hookEvents is every event wired to the same matcher-less shim; the payload's hook_event_name says
// which fired, so one identical entry per event suffices.
var hookEvents = []string{
	"SessionStart", "SessionEnd", "PreToolUse", "PostToolUse", "PostToolUseFailure", "Notification", "Stop",
	"UserPromptSubmit", "SubagentStop", "PermissionRequest",
}

const hookCommandTimeoutSeconds = 5

type hookCommand struct {
	Type    string `json:"type"`
	Command string `json:"command"`
	Timeout int    `json:"timeout"`
}

// hookMatcherEntry mirrors the installed CLI's own {matcher?: string, hooks: [...]} shape — no
// matcher field at all here, since every entry below matches everything.
type hookMatcherEntry struct {
	Hooks []hookCommand `json:"hooks"`
}

// permissionsEntry is the settings `permissions` object, only the key Kira sets.
type permissionsEntry struct {
	AdditionalDirectories []string `json:"additionalDirectories,omitempty"`
}

// hooksDocument is hooks.json's own top-level shape — the settings hook map is
// partialRecord(enum(events), array(hookMatcherEntry)), read from the installed CLI's own schema.
type hooksDocument struct {
	Hooks       map[string][]hookMatcherEntry `json:"hooks"`
	StatusLine  *statusLineEntry              `json:"statusLine,omitempty"`
	Permissions *permissionsEntry             `json:"permissions,omitempty"`
}

// Generated with encoding/json over a Go struct, never hand-assembled JSON text.
func buildHooksDocument(quotedShimCommand string, statusLine *statusLineEntry, addDirs []string) ([]byte, error) {
	doc := hooksDocument{Hooks: make(map[string][]hookMatcherEntry, len(hookEvents)), StatusLine: statusLine}
	if len(addDirs) > 0 {
		doc.Permissions = &permissionsEntry{AdditionalDirectories: addDirs}
	}
	for _, event := range hookEvents {
		doc.Hooks[event] = []hookMatcherEntry{{
			Hooks: []hookCommand{{Type: "command", Command: quotedShimCommand, Timeout: hookCommandTimeoutSeconds}},
		}}
	}
	encoded, err := json.MarshalIndent(doc, "", "  ")
	if err != nil {
		return nil, fmt.Errorf("claude hooks: encode hooks.json: %w", err)
	}
	return encoded, nil
}

// ComposeLaunch appends after `--settings`. A mkdtemp-derived path never contains either; the check
// exists so a future change here cannot silently produce a broken command.
func shellSingleQuote(s string) (string, error) {
	if strings.ContainsAny(s, "'\n") {
		return "", fmt.Errorf("claude hooks: path cannot be safely single-quoted: %q", s)
	}
	return "'" + s + "'", nil
}
