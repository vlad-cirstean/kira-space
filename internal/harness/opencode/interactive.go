package opencode

import (
	"cmp"
	"encoding/json"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/loginshell"
)

// A model is passed with -m only when the spec names one, else the TUI uses the user's own default;
// the TUI has no effort flag, so Effort is never passed (`--variant` is `opencode run` only).
// OpenCode assigns a new session's id itself (FindSession).
func (p *Provider) InteractiveCommand(s harness.InteractiveSpec) harness.Launch {
	bin := s.Bin
	if bin == "" {
		bin = p.Command()
	}
	l := harness.Launch{}
	flags := ""
	if s.Resume {
		flags = " -s " + loginshell.Quote(s.SessionID)
		l.SessionID = s.SessionID
	}
	if s.Model != "" && s.Model != defaultModel {
		flags += " -m " + loginshell.Quote(s.Model)
	}
	if cfg := interactiveConfig(s); cfg != "" {
		l.Env = append(l.Env, "OPENCODE_CONFIG="+cfg)
	}
	if perm := interactivePermission(s); perm != "" {
		l.Env = append(l.Env, "OPENCODE_PERMISSION="+perm)
	}
	if s.App != nil {
		l.Env = append(l.Env, s.App.Env...)
	}
	content, err := interactiveContent(s)
	if err != nil {
		slog.Warn("opencode: app settings not applied", "scope", "opencode", "err", err)
	}
	if content != "" {
		l.Env = append(l.Env, "OPENCODE_CONFIG_CONTENT="+content)
	}
	var ew envWords
	if s.Hermetic {
		// The words run after the login profile, so a profile export cannot bring user config back.
		ew = hermeticWords(isolatedConfigHome(s.IsolationDir), ownLayers(l.Env))
	}
	sb := s.Sandbox
	if sb != nil {
		ew.unset = append(slices.Clone(sb.Unset), ew.unset...)
		ew.set = append(slices.Clone(sb.Env), ew.set...)
	}
	if !s.Hermetic && sb == nil {
		l.Command = bin + flags
		return l
	}
	words := append([]string{"/usr/bin/env"}, ew.quoted()...)
	if sb != nil {
		sbin := cmp.Or(sb.Bin, harness.DefaultSandboxBin)
		words = append(words, loginshell.Quote(sbin), "-f", loginshell.Quote(sb.Profile))
	}
	l.Command = strings.Join(words, " ") + " " + bin + flags
	return l
}

// interactiveConfig is the OPENCODE_CONFIG path: the grant file, or the app's mcp file if any. A
// failed merge leaves the grant alone.
func interactiveConfig(s harness.InteractiveSpec) string {
	app := appMCPFile(s.App)
	if app == "" || s.MCPConfig == "" {
		return cmp.Or(s.MCPConfig, app)
	}
	if err := mergeMCP(app, []string{app, s.MCPConfig}); err != nil {
		slog.Warn("opencode: app MCP servers not applied", "scope", "opencode", "err", err)
		return s.MCPConfig
	}
	return app
}

// interactivePermission is the OPENCODE_PERMISSION document, "" when the launch needs none.
func interactivePermission(s harness.InteractiveSpec) string {
	doc := map[string]any{}
	if len(s.AddDirs) > 0 {
		dirs := ruleSet{}
		for _, d := range s.AddDirs {
			dirs.add(filepath.ToSlash(filepath.Clean(d))+"/**", "allow")
		}
		doc["external_directory"] = dirs
	}
	perm := map[string]*ruleSet{}
	if interactiveNeedsPermission {
		rules, err := translateRules(s.AllowedTools, "allow")
		if err == nil {
			mergeRules(perm, rules)
		}
	}
	if len(s.DisallowedTools) > 0 {
		rules, err := translateRules(s.DisallowedTools, "deny")
		if err != nil {
			slog.Warn("opencode: tool denials not applied", "scope", "opencode", "err", err)
		}
		mergeRules(perm, rules)
	}
	for k, v := range perm {
		doc[k] = v
	}
	if len(doc) == 0 {
		return ""
	}
	b, err := json.Marshal(doc)
	if err != nil {
		return ""
	}
	return string(b)
}

// TakesBriefFile: the plugin posts a session's creation without waiting, so the brief is one more
// instructions file.
func (*Provider) TakesBriefFile() bool { return true }

func (*Provider) WithPrompt(command, prompt string) string {
	return command + " --prompt " + loginshell.Quote(prompt)
}
