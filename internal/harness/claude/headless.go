package claude

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude/hooks"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/linewriter"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/procroots"
)

// gracefulStopDelay is SIGTERM's grace window before SIGKILL; a var so a test can shorten it.
var gracefulStopDelay = 2 * time.Second

var killGroup = procgroup.Kill

func onStdout(h harness.Handler, line string, emit func(harness.Line)) {
	if h.OnResult != nil {
		if r, ok := parseResult(line); ok {
			h.OnResult(r)
		}
	}
	for _, l := range parseLine(line) {
		emit(l)
	}
}

func settingSources(s harness.HeadlessSpec) string {
	if s.Isolated {
		if len(s.UserMCP) > 0 {
			return "user"
		}
		return ""
	}
	switch s.Config {
	case harness.ConfigUser:
		if s.Hermetic {
			return ""
		}
		return "user"
	case harness.ConfigAll:
		if s.Hermetic {
			return hermeticSources
		}
		return "user,project,local"
	}
	return ""
}

// Project .mcp.json servers never load, so a repo cannot supply the command behind a ticked name.
func userMCPSettings(s harness.HeadlessSpec) string {
	type server struct {
		Name string `json:"serverName"`
	}
	allowed := make([]server, 0, len(s.GrantMCP)+len(s.UserMCP))
	for _, n := range s.GrantMCP {
		allowed = append(allowed, server{n})
	}
	for _, n := range s.UserMCP {
		allowed = append(allowed, server{n})
	}
	b, _ := json.Marshal(struct {
		DisableAllHooks         bool     `json:"disableAllHooks"`
		AllowedMcpServers       []server `json:"allowedMcpServers"`
		EnableAllProjectServers bool     `json:"enableAllProjectMcpServers"`
		EnabledMcpjsonServers   []string `json:"enabledMcpjsonServers"`
	}{true, allowed, false, []string{}})
	return string(b)
}

// mergedSettingsPath is where an isolated run's app settings and user-MCP keys are written as one
// file.
func mergedSettingsPath(appFile string) string {
	return strings.TrimSuffix(appFile, ".json") + ".isolated.json"
}

// writeMergedSettings writes the file Script points at when an isolated run has both app settings
// and user MCP servers; the user-MCP keys win.
func writeMergedSettings(s harness.HeadlessSpec) (string, error) {
	if s.App == nil || !s.Isolated || len(s.UserMCP) == 0 || s.App.Files["settings"] == "" {
		return "", nil
	}
	src, err := os.ReadFile(s.App.Files["settings"])
	if err != nil {
		return "", fmt.Errorf("claude: read app settings: %w", err)
	}
	doc := map[string]json.RawMessage{}
	if err := json.Unmarshal(src, &doc); err != nil {
		return "", fmt.Errorf("claude: app settings: %w", err)
	}
	extra := map[string]json.RawMessage{}
	if err := json.Unmarshal([]byte(userMCPSettings(s)), &extra); err != nil {
		return "", err
	}
	for k, v := range extra {
		doc[k] = v
	}
	b, err := json.Marshal(doc)
	if err != nil {
		return "", err
	}
	path := mergedSettingsPath(s.App.Files["settings"])
	return path, os.WriteFile(path, b, 0o600)
}

// sandboxWords is the env and sandbox-exec wrapper put in front of the agent; none without a
// sandbox.
func sandboxWords(sb *harness.SandboxExec) []string {
	if sb == nil {
		return nil
	}
	words := []string{"/usr/bin/env"}
	for _, name := range sb.Unset {
		words = append(words, "-u", loginshell.Quote(name))
	}
	for _, kv := range sb.Env {
		words = append(words, loginshell.Quote(kv))
	}
	sbin := sb.Bin
	if sbin == "" {
		sbin = harness.DefaultSandboxBin
	}
	return append(words, loginshell.Quote(sbin), "-f", loginshell.Quote(sb.Profile))
}

// Script is the shell text that execs claude under the login shell, matching the TUI's PATH; the
// bearer token stays in the MCP config.
func Script(s harness.HeadlessSpec) string {
	bin := s.Bin
	if bin == "" {
		bin = "claude"
	}
	session := []string{"--session-id", loginshell.Quote(s.SessionID)}
	if s.Resume != "" {
		session = []string{"--resume", loginshell.Quote(s.Resume)}
	}
	words := append([]string{"exec"}, sandboxWords(s.Sandbox)...)
	words = append(words, bin, "-p", "--output-format", "stream-json", "--verbose")
	words = append(words, session...)
	for _, p := range s.MCPConfigs {
		words = append(words, "--mcp-config", loginshell.Quote(p))
	}
	if s.App != nil && s.App.Files["mcp"] != "" {
		words = append(words, "--mcp-config", loginshell.Quote(s.App.Files["mcp"]))
	}
	if s.Model != "" {
		words = append(words, "--model", loginshell.Quote(s.Model))
	}
	if s.MaxBudgetUSD > 0 {
		words = append(words, "--max-budget-usd", strconv.FormatFloat(s.MaxBudgetUSD, 'f', -1, 64))
	}
	if s.ContextFile != "" {
		words = append(words, appendSystemPromptFileFlag, loginshell.Quote(s.ContextFile))
	}
	words = append(words, "--setting-sources", loginshell.Quote(settingSources(s)))
	appSettings := ""
	if s.App != nil {
		appSettings = s.App.Files["settings"]
	}
	if s.Isolated && len(s.UserMCP) > 0 && appSettings != "" {
		// One --settings only: the merge order of repeated flags is not documented.
		words = append(words, "--settings", loginshell.Quote(mergedSettingsPath(appSettings)))
	} else if appSettings != "" {
		words = append(words, "--settings", loginshell.Quote(appSettings))
	}
	if s.Isolated {
		if len(s.UserMCP) > 0 {
			if appSettings == "" {
				words = append(words, "--settings", loginshell.Quote(userMCPSettings(s)))
			}
		} else {
			words = append(words, "--strict-mcp-config")
		}
		words = append(words, "--permission-prompts", "none")
	}
	if len(s.AddDirs) > 0 {
		words = append(words, "--add-dir")
		for _, d := range s.AddDirs {
			words = append(words, loginshell.Quote(d))
		}
	}
	if s.Tools != nil {
		words = append(words, "--tools", loginshell.Quote(strings.Join(s.Tools, ",")))
	}
	if len(s.AllowedTools) > 0 {
		words = append(words, "--allowedTools")
		for _, t := range s.AllowedTools {
			words = append(words, loginshell.Quote(t))
		}
	}
	if len(s.DisallowedTools) > 0 {
		words = append(words, "--disallowedTools")
		for _, t := range s.DisallowedTools {
			words = append(words, loginshell.Quote(t))
		}
	}
	return strings.Join(words, " ")
}

// RunHeadless starts claude, feeds the prompt on stdin and streams parsed output to h until it
// exits.
func (p *Provider) RunHeadless(ctx context.Context, spec harness.HeadlessSpec, h harness.Handler) (harness.Exit, error) {
	if spec.Timeout <= 0 {
		return harness.Exit{}, errors.New("claude: HeadlessSpec.Timeout must be positive")
	}
	if spec.Isolated && spec.App != nil && spec.App.Files["mcp"] != "" {
		return harness.Exit{}, errors.New("claude: an isolated run takes no app mcp file")
	}
	if merged, err := writeMergedSettings(spec); err != nil {
		return harness.Exit{}, err
	} else if merged != "" {
		defer os.Remove(merged)
	}
	if spec.Hermetic && len(spec.UserMCP) > 0 {
		return harness.Exit{}, errors.New("claude: a hermetic run loads no user MCP servers")
	}
	if _, err := p.Locate(ctx, spec.Bin); err != nil {
		var ie *ipcerr.Error
		if errors.As(err, &ie) {
			return harness.Exit{}, errors.New(ie.Message)
		}
		return harness.Exit{}, err
	}
	shell, login := loginshell.ResolveShell(os.Getenv, loginshell.IsExecutableFile)
	argv := loginshell.BuildArgv(shell, login, Script(spec))
	env := spec.Env
	if env == nil {
		env = os.Environ()
	}
	env = append(slices.Clone(env), hooks.MCPToolTimeoutEnv)
	if spec.Hermetic {
		env = append(env, hermeticEnv...)
	}

	stdout, stderr := p.Streams(h)
	var sp harness.Spawner = harness.LocalSpawner{}
	if spec.Spawner != nil {
		sp = spec.Spawner
	}
	ex, err := sp.Run(ctx, argv, procgroup.Opts{
		Dir: spec.Dir, Env: env, Stdin: strings.NewReader(spec.Prompt), Stdout: stdout, Stderr: stderr,
		Timeout: spec.Timeout, Grace: gracefulStopDelay, Kill: killGroup,
		OnStart: func(pid int) func() {
			untrack := procroots.Agents.Track(pid)
			if h.OnStart != nil {
				h.OnStart(pid)
			}
			return untrack
		},
	})
	stdout.Flush()
	stderr.Flush()
	if err != nil {
		return harness.Exit{}, err
	}
	if ex.Incomplete {
		slog.Warn("claude: headless output may be incomplete", "scope", "harness", "dir", spec.Dir)
	}
	return harness.Exit{Code: ex.Code, TimedOut: ex.TimedOut, Cancelled: ex.Cancelled}, nil
}

// Streams turns raw stdout and stderr into h's callbacks, one line at a time; the caller flushes.
func (*Provider) Streams(h harness.Handler) (stdout, stderr harness.FlushWriter) {
	var mu sync.Mutex
	emit := func(l harness.Line) {
		if h.OnLine != nil {
			h.OnLine(l)
		}
	}
	stdout = linewriter.New(func(line string) {
		mu.Lock()
		defer mu.Unlock()
		onStdout(h, line, emit)
	})
	stderr = linewriter.New(func(line string) {
		mu.Lock()
		defer mu.Unlock()
		if strings.TrimSpace(line) != "" {
			emit(harness.Line{Stream: harness.StreamStderr, Text: line})
		}
	})
	return stdout, stderr
}

// ScrubEnv drops the variables that tie a child to the Claude Code session running this process.
func (*Provider) ScrubEnv(environ []string) []string { return ScrubSessionEnv(environ) }
