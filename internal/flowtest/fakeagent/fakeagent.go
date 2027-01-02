// Fake agent CLI for flows, run as a re-executed test binary or cmd/fakeclaude; KIRA_FAKE_SCEN
// scenario data drives it, so streams extend testdata, not code.
package fakeagent

import (
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"os"
	"os/exec"
	"os/signal"
	"path/filepath"
	"regexp"
	"slices"
	"sort"
	"strconv"
	"strings"
	"sync"
	"syscall"
	"time"

	"github.com/google/renameio/v2"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// mcpServer is the name the app gives its MCP server in the config it writes.
const mcpServer = "kira-space"

const (
	EnvScenario = "KIRA_FAKE_SCEN"
	EnvDir      = "KIRA_FAKE_DIR"
)

type Scenario struct {
	// Claude maps a repo name (worktree parent directory, "*" fallback) to one Action per attempt;
	// the last repeats.
	Claude map[string][]Action `json:"claude,omitempty"`
	// OpenCode is Claude's counterpart for the fake opencode's `run` calls, keyed the same way.
	OpenCode map[string][]Action `json:"opencode,omitempty"`
	// Prompts answer headless calls by --system-prompt before any Claude action; first match wins
	// and still counts as an attempt.
	Prompts []PromptRule `json:"prompts,omitempty"`
	// Gh rules are tried in order; first whose Match is a substring of the joined args answers.
	Gh []GhRule `json:"gh,omitempty"`
	// Kubectl rules answer the fake kubectl the same way.
	Kubectl []KubectlRule `json:"kubectl,omitempty"`
	// Docker rules answer the fake docker (flowharness.WithFakeDocker) like Kubectl rules.
	Docker []KubectlRule `json:"docker,omitempty"`
}

func (s Scenario) Encode() string {
	b, err := json.Marshal(s)
	if err != nil {
		panic(err)
	}
	return string(b)
}

// Action names: "done", "needs_input", "failed" call finish_step with that status; "result:<id>"
// with that result id; "fail" exits 1 with stderr; "nofinish" ends without finish_step; "lost"
// exits 1 with no-conversation for --resume; "sleep" blocks an hour.
type Action struct {
	Name string `json:"name,omitempty"`
	// Sh runs a snippet through sh in the agent's cwd (an agent commit).
	Sh  string    `json:"sh,omitempty"`
	MCP []MCPCall `json:"mcp,omitempty"`
	// Parallel runs the MCP calls at once and records results in call order.
	Parallel bool   `json:"parallel,omitempty"`
	Emit     string `json:"emit,omitempty"`
	WaitFile string `json:"waitFile,omitempty"`
	// MCPAfter calls tools once WaitFile exists: a session acting again later.
	MCPAfter []MCPCall `json:"mcpAfter,omitempty"`
	// WaitBefore blocks until the path exists, before the shell and MCP calls run.
	WaitBefore string `json:"waitBefore,omitempty"`
	// TaskFiles are written under the prompt's task folder after WaitBefore and before the shell
	// ("" deletes).
	TaskFiles map[string]string `json:"taskFiles,omitempty"`
	// Draft is written to the handover draft path the prompt names, right after TaskFiles.
	Draft string `json:"draft,omitempty"`
	// Stderr replaces the "fail" message.
	Stderr string `json:"stderr,omitempty"`
	Exit   *int   `json:"exit,omitempty"`
}

func (a *Action) UnmarshalJSON(b []byte) error {
	var name string
	if json.Unmarshal(b, &name) == nil {
		*a = Action{Name: name}
		return nil
	}
	type plain Action
	var p plain
	if err := json.Unmarshal(b, &p); err != nil {
		return err
	}
	*a = Action(p)
	return nil
}

// MCPCall is one tool call on a server in --mcp-config; an empty Tool only writes Files.
type MCPCall struct {
	Server string         `json:"server"`
	Tool   string         `json:"tool"`
	Args   map[string]any `json:"args,omitempty"`
	// Tolerate records a tool error as the result and carries on.
	Tolerate bool `json:"tolerate,omitempty"`
	// Files are written under the prompt's task folder before the call.
	Files map[string]string `json:"files,omitempty"`
}

// Doc narrows the rule to one document: the prompt's first "path" (else "source") basename, or
// KIRA_DOC for nested calls.
type PromptRule struct {
	System   string `json:"system"`
	Doc      string `json:"doc,omitempty"`
	Fail     int    `json:"fail,omitempty"`
	WaitFile string `json:"waitFile,omitempty"`
	Emit     string `json:"emit,omitempty"`
}

type GhRule struct {
	Match  string `json:"match"`
	Stdout string `json:"stdout,omitempty"`
	Emit   string `json:"emit,omitempty"`
	Stderr string `json:"stderr,omitempty"`
	Exit   int    `json:"exit,omitempty"`
	// PidFile receives "<own pid>\n<child pid>" (child 0 without SpawnChild) before output starts.
	PidFile string `json:"pidFile,omitempty"`
	// SpawnChild forks `sleep 600` into gh's process group, stdio /dev/null.
	SpawnChild bool `json:"spawnChild,omitempty"`
	// ChildIgnoresTerm makes the child ignore SIGTERM, so only a group SIGKILL ends it.
	ChildIgnoresTerm bool `json:"childIgnoresTerm,omitempty"`
	// ChildHoldsStdout gives the child gh's stdout, so the pipe stays open after gh exits.
	ChildHoldsStdout bool `json:"childHoldsStdout,omitempty"`
	// Hang sleeps after output until killed; gh itself keeps default SIGTERM handling.
	Hang bool `json:"hang,omitempty"`
}

// KubectlRule is one answer of the fake kubectl; Stdout is written as is.
type KubectlRule struct {
	Match  string `json:"match"`
	Stdout string `json:"stdout,omitempty"`
	Stderr string `json:"stderr,omitempty"`
	Exit   int    `json:"exit,omitempty"`
	// Follow prints a line every 50 ms until killed, as `logs -f` does.
	Follow bool `json:"follow,omitempty"`
	// SpawnChild forks `sleep 600` into the same process group.
	SpawnChild bool `json:"spawnChild,omitempty"`
	// PidFile receives "<own pid>\n<child pid>" (child 0 without SpawnChild) before output starts.
	PidFile string `json:"pidFile,omitempty"`
	// IgnoreTerm ignores SIGTERM, so only the SIGKILL escalation ends the process.
	IgnoreTerm bool `json:"ignoreTerm,omitempty"`
}

// Persona is the generic agent CLI that interactive sessions of a test-only provider run: it
// records argv and idles until stdin closes.
const Persona = "kira-fake-agent"

const PersonaContextFlag = "--context"

// LeanArg is the persona's first argument for a lean provider: the persona then assigns the session
// its own id.
const LeanArg = "lean"

const LeanSessions = "sessions.jsonl"

const PersonaAppConfigFlag = "--app-config"

// EnvRecordEnv lists, comma separated, the env variables a call records as NAME=value lines in
// <stem>.appenv.
const EnvRecordEnv = "KIRA_FAKE_RECORD_ENV"

const EnvPersonaConfig = "KIRA_FAKE_CONFIG"

// LeanSession is one session a lean persona assigned itself; StartedAt is Unix milliseconds.
type LeanSession struct {
	ID        string `json:"id"`
	Cwd       string `json:"cwd"`
	StartedAt int64  `json:"startedAt"`
}

// Run plays the named tool for one invocation and returns its exit code.
func Run(name string, args []string) int {
	var scen Scenario
	if (name == "kubectl" || name == "docker" || name == "gh") && os.Getenv(EnvDir) == "" {
		// Kira runs these with a minimal environment, so find the harness files next to the bin
		// dir.
		fake := filepath.Join(filepath.Dir(filepath.Dir(os.Args[0])), "fake")
		os.Setenv(EnvDir, fake)
		os.Setenv(EnvScenario, filepath.Join(fake, "scenario.json"))
	}
	raw := []byte(os.Getenv(EnvScenario))
	if len(raw) > 0 && raw[0] != '{' { // a path, as the e2e-real fixture sets it
		raw, _ = os.ReadFile(string(raw))
	}
	_ = json.Unmarshal(raw, &scen)
	dir := os.Getenv(EnvDir)
	switch name {
	case "claude":
		return runClaude(scen, dir, args)
	case "gh":
		return runGh(scen, dir, args)
	case "kubectl":
		return runKubectl(scen, dir, args)
	case "docker":
		return runDocker(scen, dir, args)
	case OpenCode:
		return runOpenCode(scen, dir, args)
	case "fake-mcp":
		return runFakeMCP()
	case Persona:
		return runPersona(dir, args)
	}
	fmt.Fprintln(os.Stderr, "fakeagent: unknown tool", name)
	return 127
}

// nextCount claims the next call number: O_EXCL on <stem>-<n>.claim gives concurrent processes
// distinct numbers.
func nextCount(dir, stem string) int {
	n := 1
	for ; ; n++ {
		f, err := os.OpenFile(filepath.Join(dir, fmt.Sprintf("%s-%d.claim", stem, n)), os.O_CREATE|os.O_EXCL|os.O_WRONLY, 0o644)
		if err == nil {
			_ = f.Close()
			break
		}
		if !os.IsExist(err) {
			break
		}
	}
	_ = renameio.WriteFile(filepath.Join(dir, stem+".count"), []byte(fmt.Sprint(n)), 0o644)
	return n
}

func writeFile(path string, data []byte) {
	_ = renameio.WriteFile(path, data, 0o644)
}

func runGh(scen Scenario, dir string, args []string) int {
	n := nextCount(dir, "gh")
	writeFile(filepath.Join(dir, fmt.Sprintf("gh-%d.args", n)), []byte(strings.Join(args, "\n")))
	joined := strings.Join(args, " ")
	for _, r := range scen.Gh {
		if !strings.Contains(joined, r.Match) {
			continue
		}
		if r.PidFile != "" {
			child := 0
			if r.SpawnChild {
				child = spawnSleeper(r.ChildIgnoresTerm, r.ChildHoldsStdout)
			}
			writeFile(r.PidFile, []byte(fmt.Sprintf("%d\n%d", os.Getpid(), child)))
		}
		_, _ = os.Stdout.WriteString(r.Stdout)
		if r.Emit != "" {
			raw, err := os.ReadFile(r.Emit)
			if err != nil {
				fmt.Fprintln(os.Stderr, "fakeagent:", err)
				return 3
			}
			_, _ = os.Stdout.Write(raw)
		}
		if r.Stderr != "" {
			fmt.Fprintln(os.Stderr, r.Stderr)
		}
		if r.Hang {
			time.Sleep(time.Hour)
		}
		return r.Exit
	}
	fmt.Fprintln(os.Stderr, "fakeagent: no gh rule for:", joined)
	return 1
}

// spawnSleeper forks `sleep 600` into the caller's process group; returns its pid, 0 on failure.
func spawnSleeper(ignoreTerm, holdStdout bool) int {
	c := exec.Command("sleep", "600")
	if ignoreTerm {
		c = exec.Command("sh", "-c", "trap '' TERM; exec sleep 600")
	}
	if holdStdout {
		c.Stdout = os.Stdout
	}
	if err := c.Start(); err != nil {
		return 0
	}
	return c.Process.Pid
}

func runKubectl(scen Scenario, dir string, args []string) int {
	return runRuled("kubectl", scen.Kubectl, dir, args)
}

func runDocker(scen Scenario, dir string, args []string) int {
	return runRuled("docker", scen.Docker, dir, args)
}

func runRuled(tool string, rules []KubectlRule, dir string, args []string) int {
	n := nextCount(dir, tool)
	writeFile(filepath.Join(dir, fmt.Sprintf("%s-%d.args", tool, n)), []byte(strings.Join(args, "\n")))
	joined := strings.Join(args, " ")
	for _, r := range rules {
		if !strings.Contains(joined, r.Match) {
			continue
		}
		if r.IgnoreTerm {
			signal.Ignore(syscall.SIGTERM)
		}
		if r.PidFile != "" {
			child := 0
			if r.SpawnChild {
				child = spawnSleeper(false, false)
			}
			writeFile(r.PidFile, []byte(fmt.Sprintf("%d\n%d", os.Getpid(), child)))
		}
		_, _ = os.Stdout.WriteString(r.Stdout)
		if r.Stderr != "" {
			fmt.Fprintln(os.Stderr, r.Stderr)
		}
		for i := 0; r.Follow; i++ {
			fmt.Fprintf(os.Stdout, "line %d\n", i)
			time.Sleep(50 * time.Millisecond)
		}
		return r.Exit
	}
	fmt.Fprintln(os.Stderr, "fakeagent: no", tool, "rule for:", joined)
	return 1
}

func runClaude(scen Scenario, dir string, args []string) int {
	if len(args) >= 2 && args[0] == "mcp" {
		switch args[1] {
		case "list":
			return runMCPList(dir, args)
		case "add-json", "remove":
			return runMCPEdit(dir, args)
		}
	}
	cwd, _ := os.Getwd()
	repo := filepath.Base(filepath.Dir(cwd))
	action := pickAction(scen, dir, repo, cwd, args)
	headless := slices.Contains(args, "-p") || slices.Contains(args, "--print")
	if headless {
		if code, done := startHeadless(scen, dir, action.stem, args); done {
			return code
		}
	} else {
		recordTUIInput(action.stem)
	}
	if code, done := runSideEffects(action.Action, dir, cwd, args); done {
		return code
	}
	return finishAction(action.Action, args, headless)
}

type pickedAction struct {
	Action
	stem string
}

// pickAction selects this call's scripted action and records args, cwd, env and MCP configs.
func pickAction(scen Scenario, dir, repo, cwd string, args []string) pickedAction {
	actions := scen.Claude[repo]
	if len(actions) == 0 {
		actions = scen.Claude["*"]
	}
	n := nextCount(dir, repo)
	action := Action{Name: "done"}
	if len(actions) > 0 {
		action = actions[min(n, len(actions))-1]
	}
	stem := filepath.Join(dir, fmt.Sprintf("%s-%d", repo, n))
	writeFile(stem+".cwd", []byte(cwd))
	writeFile(stem+".pid", []byte(strconv.Itoa(os.Getpid())))
	recordEnv(stem)
	for i, cfg := range argsAfter(args, "--mcp-config") {
		if raw, err := os.ReadFile(cfg); err == nil {
			writeFile(fmt.Sprintf("%s.mcp%d", stem, i), raw)
		}
	}
	if settings := argAfter(args, "--settings"); settings != "" {
		writeFile(stem+".settings", settingsBytes(settings))
	}
	recordAppEnv(stem)
	recordContext(stem, args, "--append-system-prompt-file")
	writeFile(stem+".args", []byte(strings.Join(args, "\n"))) // marker: the call is fully recorded
	curStem = stem
	return pickedAction{Action: action, stem: stem}
}

// runSideEffects plays the action's shell, MCP calls, emit and wait; done reports an early exit
// code.
func runSideEffects(action Action, dir, cwd string, args []string) (code int, done bool) {
	for action.WaitBefore != "" {
		if _, err := os.Stat(action.WaitBefore); err == nil {
			break
		}
		time.Sleep(50 * time.Millisecond)
	}
	changeTaskFiles(action.TaskFiles)
	writeDraftNamed(action.Draft)
	if action.Sh != "" {
		cmd := exec.Command("sh", "-c", action.Sh)
		cmd.Dir = cwd
		if out, err := cmd.CombinedOutput(); err != nil {
			fmt.Fprintf(os.Stderr, "sh: %v\n%s", err, out)
			return 4, true
		}
	}
	if code, done := runMCPCalls(action, dir, args); done {
		return code, true
	}
	if action.Emit != "" {
		raw, err := os.ReadFile(action.Emit)
		if err != nil {
			fmt.Fprintln(os.Stderr, "fakeagent:", err)
			return 3, true
		}
		_, _ = os.Stdout.Write(raw)
	}
	if action.WaitFile != "" {
		for {
			if _, err := os.Stat(action.WaitFile); err == nil {
				break
			}
			time.Sleep(50 * time.Millisecond)
		}
	}
	if code, done := runMCPCalls(Action{MCP: action.MCPAfter}, dir, args); done {
		return code, true
	}
	if action.Exit != nil {
		return *action.Exit, true
	}
	return 0, false
}

// runMCPCalls plays the MCP calls in order, or at once for a Parallel action.
func runMCPCalls(action Action, dir string, args []string) (code int, done bool) {
	type outcome struct {
		res *mcp.CallToolResult
		err error
	}
	cfg := argsAfter(args, "--mcp-config")
	outs := make([]outcome, len(action.MCP))
	play := func(i int) {
		c := action.MCP[i]
		writeTaskFiles(c.Files)
		if c.Tool == "" {
			return
		}
		outs[i].res, outs[i].err = callTool(lastPrompt, cfg, args, c.Server, c.Tool, c.Args)
	}
	if action.Parallel {
		var wg sync.WaitGroup
		for i := range action.MCP {
			wg.Add(1)
			go func() { defer wg.Done(); play(i) }()
		}
		wg.Wait()
	}
	for i, c := range action.MCP {
		if !action.Parallel {
			play(i)
		}
		if c.Tool == "" {
			continue
		}
		o := outs[i]
		if o.err != nil && o.res != nil && c.Tolerate {
			recordMCPResult(dir, c.Tool, c.Args, o.res)
			continue
		}
		if o.err != nil {
			fmt.Fprintln(os.Stderr, "mcp:", o.err)
			return 3, true
		}
		recordMCPResult(dir, c.Tool, c.Args, o.res)
	}
	return 0, false
}

// finishAction ends the run per the action's name, calling finish_step where the name asks.
func finishAction(action Action, args []string, headless bool) int {
	cfg := argAfter(args, "--mcp-config")
	finish := func(status string) int {
		if _, err := callTool(lastPrompt, []string{cfg}, nil, mcpServer, "finish_step", map[string]any{"status": status, "reason": "summary-" + status}); err != nil {
			fmt.Fprintln(os.Stderr, "finish_step:", err)
			return 3
		}
		emitJSON(map[string]any{"type": "result", "subtype": "success", "num_turns": 2})
		return 0
	}
	if id, ok := strings.CutPrefix(action.Name, "result:"); ok {
		return finish(id)
	}
	switch action.Name {
	case "done":
		emitJSON(map[string]any{"type": "assistant", "message": map[string]any{"content": []any{map[string]any{
			"type": "tool_use", "id": "t-bash", "name": "Bash", "input": map[string]any{"command": "git status"},
		}}}})
		return finish("done")
	case "needs_input", "failed":
		return finish(action.Name)
	case "fail":
		fmt.Fprintln(os.Stderr, cmpStr(action.Stderr, "fake claude: scripted failure"))
		return 1
	case "lost":
		fmt.Fprintln(os.Stderr, "No conversation found with session ID: "+argAfter(args, "--resume"))
		return 1
	case "sleep":
		time.Sleep(time.Hour)
	case "":
		return 0
	}
	if headless {
		emitJSON(map[string]any{"type": "result", "subtype": "success", "num_turns": 1})
	}
	return 0 // "nofinish"
}

var (
	lastPrompt  []byte
	curStem     string // the picked call's file stem
	promptFiles = regexp.MustCompile(`This task's Details files live in (.+?); see README\.md there`)
	draftNamed  = regexp.MustCompile(`Write your handover to (handovers/draft-\S+?\.md) before you finish`)
	draftAsked  = regexp.MustCompile(`write (handovers/draft-[^ ,]+?\.md), then call state step\.finish`)
)

func writeTaskFiles(files map[string]string) {
	m := promptFiles.FindSubmatch(lastPrompt)
	if m == nil {
		return
	}
	for rel, body := range files {
		path := filepath.Join(string(m[1]), rel)
		_ = os.MkdirAll(filepath.Dir(path), 0o755)
		_ = os.WriteFile(path, []byte(body), 0o644)
	}
}

// changeTaskFiles writes files under the prompt's task folder in path order; an empty body deletes.
func changeTaskFiles(files map[string]string) {
	m := promptFiles.FindSubmatch(lastPrompt)
	if m == nil {
		return
	}
	rels := make([]string, 0, len(files))
	for rel := range files {
		rels = append(rels, rel)
	}
	sort.Strings(rels)
	for _, rel := range rels {
		path := filepath.Join(string(m[1]), rel)
		if files[rel] == "" {
			_ = os.Remove(path)
			continue
		}
		_ = os.MkdirAll(filepath.Dir(path), 0o755)
		_ = os.WriteFile(path, []byte(files[rel]), 0o644)
	}
}

// writeDraftNamed writes body to the draft the prompt's files fragment names, atomically.
func writeDraftNamed(body string) {
	d, m := draftNamed.FindSubmatch(lastPrompt), promptFiles.FindSubmatch(lastPrompt)
	if body == "" || d == nil || m == nil {
		return
	}
	path := filepath.Join(string(m[1]), string(d[1]))
	_ = os.MkdirAll(filepath.Dir(path), 0o755)
	_ = renameio.WriteFile(path, []byte(body), 0o644)
}

// writeDraftAsked writes the draft a refused done finish names, as the agent would; it reports
// whether it wrote one.
func writeDraftAsked(prompt []byte, refusal, body string) bool {
	d := draftAsked.FindStringSubmatch(refusal)
	m := promptFiles.FindSubmatch(prompt)
	if d == nil || m == nil {
		return false
	}
	path := filepath.Join(string(m[1]), d[1])
	_ = os.MkdirAll(filepath.Dir(path), 0o755)
	writeFile(path, []byte(body))
	return true
}

var promptPath = regexp.MustCompile(`"path":"([^"]*)"`)

// promptDoc is the basename of the prompt's first "path", or KIRA_DOC when none.
func promptDoc(prompt []byte) string {
	if m := promptPath.FindSubmatch(prompt); m != nil {
		return filepath.Base(string(m[1]))
	}
	return os.Getenv("KIRA_DOC")
}

func answerPrompt(scen Scenario, dir string, args []string) (code int, answered bool) {
	system, doc := argAfter(args, "--system-prompt"), os.Getenv("KIRA_DOC")
	for i, r := range scen.Prompts {
		if !strings.Contains(system, r.System) || (r.Doc != "" && r.Doc != doc) {
			continue
		}
		if r.Fail > 0 {
			if nextCount(dir, fmt.Sprintf("rule-%d", i)) <= r.Fail {
				emitJSON(map[string]any{"type": "result", "subtype": "error_max_budget_usd", "is_error": true})
				return 0, true
			}
			continue
		}
		for r.WaitFile != "" {
			if _, err := os.Stat(r.WaitFile); err == nil {
				break
			}
			time.Sleep(50 * time.Millisecond)
		}
		if r.Emit != "" {
			raw, err := os.ReadFile(r.Emit)
			if err != nil {
				fmt.Fprintln(os.Stderr, "fakeagent:", err)
				return 3, true
			}
			_, _ = os.Stdout.Write(raw)
		}
		return 0, true
	}
	return 0, false
}

// startHeadless records the prompt and plays a matching PromptRule; done is true when the rule
// answered the call.
func startHeadless(scen Scenario, dir, stem string, args []string) (code int, done bool) {
	prompt, _ := io.ReadAll(os.Stdin)
	lastPrompt = prompt
	_ = os.WriteFile(stem+".prompt", prompt, 0o644)
	if doc := promptDoc(prompt); doc != "" {
		_ = os.Setenv("KIRA_DOC", doc)
	}
	if code, answered := answerPrompt(scen, dir, args); answered {
		return code, true
	}
	// A one-document json caller parses stdout as one value, so it gets no stream.
	if argAfter(args, "--output-format") != "json" {
		emitJSON(map[string]any{"type": "system", "subtype": "init", "session_id": "fake"})
	}
	return 0, false
}

// runPersona writes argv to <dir>/kira-fake-agent-<n>.args and PTY input to .prompt, then idles
// until stdin closes.
func runPersona(dir string, args []string) int {
	stem := filepath.Join(dir, fmt.Sprintf("%s-%d", Persona, nextCount(dir, Persona)))
	record := strings.Join(args, "\n")
	if v := os.Getenv(EnvPersonaConfig); v != "" {
		record += "\n" + EnvPersonaConfig + "=" + v
	}
	recordContext(stem, args, PersonaContextFlag)
	recordAppEnv(stem)
	if raw, err := os.ReadFile(argAfter(args, PersonaAppConfigFlag)); err == nil {
		writeFile(stem+".appconfig", raw)
	}
	writeFile(stem+".args", []byte(record))
	if len(args) > 0 && args[0] == LeanArg && !slices.Contains(args, "--resume") {
		recordLeanSession(dir)
	}
	f, err := os.OpenFile(stem+".prompt", os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o644)
	if err != nil {
		fmt.Fprintln(os.Stderr, "fakeagent:", err)
		return 1
	}
	defer f.Close()
	_, _ = io.Copy(f, os.Stdin)
	return 0
}

// settingsBytes is what --settings holds: the file's bytes for a file name, else the inline JSON.
func settingsBytes(arg string) []byte {
	if !strings.HasPrefix(arg, "{") {
		if raw, err := os.ReadFile(arg); err == nil {
			return raw
		}
	}
	return []byte(arg)
}

func recordAppEnv(stem string) {
	var lines []string
	for _, name := range strings.Split(os.Getenv(EnvRecordEnv), ",") {
		if v, ok := os.LookupEnv(name); ok && name != "" {
			lines = append(lines, name+"="+v)
		}
	}
	if len(lines) > 0 {
		writeFile(stem+".appenv", []byte(strings.Join(lines, "\n")))
	}
}

// recordContext keeps the bytes of the agent context file named by flag as <stem>.context.
func recordContext(stem string, args []string, flag string) {
	if path := argAfter(args, flag); path != "" {
		if raw, err := os.ReadFile(path); err == nil {
			writeFile(stem+".context", raw)
		}
	}
}

// recordLeanSession appends the lean agent's self-assigned session to <dir>/sessions.jsonl: id,
// folder, start time.
func recordLeanSession(dir string) {
	cwd, _ := os.Getwd()
	now := time.Now()
	line, _ := json.Marshal(LeanSession{ID: fmt.Sprintf("lean-%d", now.UnixNano()), Cwd: cwd, StartedAt: now.UnixMilli()})
	f, err := os.OpenFile(filepath.Join(dir, LeanSessions), os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o644)
	if err != nil {
		return
	}
	defer f.Close()
	_, _ = f.Write(append(line, '\n'))
}

// recordTUIInput keeps what the app types into an interactive TUI session (stdin is a PTY).
func recordTUIInput(stem string) {
	go func() {
		f, err := os.OpenFile(stem+".prompt", os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o644)
		if err != nil {
			return
		}
		defer f.Close()
		_, _ = io.Copy(f, os.Stdin)
	}()
}

func emitJSON(v any) {
	raw, _ := json.Marshal(v)
	fmt.Println(string(raw))
}

// argsAfter returns the values after every occurrence of flag, up to the next flag.
func argsAfter(args []string, flag string) []string {
	var out []string
	for i, a := range args {
		if a != flag {
			continue
		}
		for _, v := range args[i+1:] {
			if strings.HasPrefix(v, "-") {
				break
			}
			out = append(out, v)
		}
	}
	return out
}

// recordEnv keeps the KIRA_* variables, and a sandbox launch's variables in <stem>.sandbox-env so
// host values never reach the KIRA_* record.
func recordEnv(stem string) {
	var lines, sandbox []string
	for _, kv := range os.Environ() {
		switch {
		case strings.HasPrefix(kv, "KIRA_PARAM_") || strings.HasPrefix(kv, "KIRA_TASK") || strings.HasPrefix(kv, "KIRA_BRANCH") || strings.HasPrefix(kv, "KIRA_AGENT_HOOK_"):
			lines = append(lines, strconv.Quote(kv))
		case strings.HasPrefix(kv, "TMPDIR=") || strings.HasPrefix(kv, "GIT_OPTIONAL_LOCKS=") || strings.HasPrefix(kv, "SSH_AUTH_SOCK=") || strings.HasPrefix(kv, "HTTPS_PROXY="):
			sandbox = append(sandbox, strconv.Quote(kv))
		}
	}
	sort.Strings(lines)
	sort.Strings(sandbox)
	writeFile(stem+".env", []byte(strings.Join(lines, "\n")))
	writeFile(stem+".sandbox-env", []byte(strings.Join(sandbox, "\n")))
}

func cmpStr(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

func argAfter(args []string, flag string) string {
	for i, a := range args {
		if a == flag && i+1 < len(args) {
			return args[i+1]
		}
	}
	return ""
}

type bearer struct{ token string }

func (b bearer) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.Header.Set("Authorization", "Bearer "+b.token)
	return http.DefaultTransport.RoundTrip(r)
}

type serverEntry struct {
	Type    string            `json:"type"`
	URL     string            `json:"url"`
	Headers map[string]string `json:"headers"`
	Command string            `json:"command"`
	Args    []string          `json:"args"`
	Env     map[string]string `json:"env"`
}

func userConfigPath() string {
	if d := os.Getenv("CLAUDE_CONFIG_DIR"); d != "" {
		return filepath.Join(d, ".claude.json")
	}
	return filepath.Join(os.Getenv("HOME"), ".claude.json")
}

func userServers() map[string]serverEntry {
	raw, err := os.ReadFile(userConfigPath())
	if err != nil {
		return nil
	}
	var cfg struct {
		MCPServers map[string]serverEntry `json:"mcpServers"`
	}
	_ = json.Unmarshal(raw, &cfg)
	return cfg.MCPServers
}

// allowedServers is the allowedMcpServers list of --settings; limited is false when it is absent.
func allowedServers(argv []string) (allowed map[string]bool, limited bool) {
	var doc struct {
		Allowed *[]struct {
			Name string `json:"serverName"`
		} `json:"allowedMcpServers"`
	}
	if json.Unmarshal([]byte(argAfter(argv, "--settings")), &doc) != nil || doc.Allowed == nil {
		return nil, false
	}
	allowed = map[string]bool{}
	for _, a := range *doc.Allowed {
		allowed[a.Name] = true
	}
	return allowed, true
}

func loadsUserSettings(argv []string) bool {
	return slices.Contains(strings.Split(argAfter(argv, "--setting-sources"), ","), "user") && !slices.Contains(argv, "--strict-mcp-config")
}

// runMCPEdit plays `claude mcp add-json` and `mcp remove` on the user config: add refuses an
// existing name, remove an absent one.
func runMCPEdit(dir string, args []string) int {
	verb := args[1]
	n := nextCount(dir, "mcp-edit")
	writeFile(filepath.Join(dir, fmt.Sprintf("mcp-%s-%d.args", verb, n)), []byte(strings.Join(args, "\n")))
	var pos []string
	for i := 2; i < len(args); i++ {
		if args[i] == "-s" || args[i] == "--scope" {
			i++
			continue
		}
		pos = append(pos, args[i])
	}
	if len(pos) == 0 {
		fmt.Fprintln(os.Stderr, "error: missing server name")
		return 1
	}
	name := pos[0]
	doc := map[string]json.RawMessage{}
	if raw, err := os.ReadFile(userConfigPath()); err == nil {
		_ = json.Unmarshal(raw, &doc)
	}
	servers := map[string]json.RawMessage{}
	if raw := doc["mcpServers"]; raw != nil {
		_ = json.Unmarshal(raw, &servers)
	}
	_, exists := servers[name]
	switch verb {
	case "add-json":
		if len(pos) < 2 || !json.Valid([]byte(pos[1])) {
			fmt.Fprintln(os.Stderr, "error: invalid JSON")
			return 1
		}
		if exists {
			fmt.Fprintf(os.Stderr, "MCP server %s already exists in user config\n", name)
			return 1
		}
		servers[name] = json.RawMessage(pos[1])
	default:
		if !exists {
			fmt.Fprintf(os.Stderr, "No MCP server named %q in user scope\n", name)
			return 1
		}
		delete(servers, name)
	}
	doc["mcpServers"], _ = json.Marshal(servers)
	out, _ := json.MarshalIndent(doc, "", "  ")
	writeFile(userConfigPath(), out)
	return 0
}

func runMCPList(dir string, args []string) int {
	n := nextCount(dir, "mcp-list")
	writeFile(filepath.Join(dir, fmt.Sprintf("mcp-list-%d.args", n)), []byte(strings.Join(args, "\n")))
	servers := userServers()
	if len(servers) == 0 {
		fmt.Println("No MCP servers configured. Use `claude mcp add` to add a server.")
		return 0
	}
	fmt.Print("Checking MCP server health…\n\n")
	names := make([]string, 0, len(servers))
	for name := range servers {
		names = append(names, name)
	}
	sort.Strings(names)
	for _, name := range names {
		e := servers[name]
		if e.Command != "" || e.Type == "stdio" {
			ok := false
			if _, err := exec.LookPath(e.Command); err == nil {
				ok = true
			}
			fmt.Printf("%s: %s - %s\n", name, strings.TrimSpace(e.Command+" "+strings.Join(e.Args, " ")), listStatus(ok))
			continue
		}
		kind := "HTTP"
		if e.Type == "sse" {
			kind = "SSE"
		}
		ctx, cancel := context.WithTimeout(context.Background(), 2*time.Second)
		ok := false
		if req, err := http.NewRequestWithContext(ctx, http.MethodGet, e.URL, nil); err == nil {
			if resp, err := http.DefaultClient.Do(req); err == nil {
				_ = resp.Body.Close()
				ok = true
			}
		}
		cancel()
		fmt.Printf("%s: %s (%s) - %s\n", name, e.URL, kind, listStatus(ok))
	}
	return 0
}

func listStatus(ok bool) string {
	if ok {
		return "✓ Connected"
	}
	return "✗ Failed to connect"
}

// callTool connects to server from the --mcp-config files or, when argv loads user servers, the
// user config, and calls one tool.
func callTool(prompt []byte, cfgPaths, argv []string, server, tool string, args map[string]any) (*mcp.CallToolResult, error) {
	res, err := callToolOnce(cfgPaths, argv, server, tool, args)
	if status, ok := finishStatus(tool, args); ok && writeDraftAsked(prompt, refusalText(res, err), "summary-"+status) {
		if curStem != "" {
			writeFile(curStem+".draft-asked", []byte(refusalText(res, err)))
		}
		return callToolOnce(cfgPaths, argv, server, tool, args)
	}
	return res, err
}

// refusalText is where a refused finish says what it wants: the error, or a state call's
// invalid-item reply.
func refusalText(res *mcp.CallToolResult, err error) string {
	if err != nil {
		return err.Error()
	}
	raw, _ := json.Marshal(res)
	return string(raw)
}

func callToolOnce(cfgPaths, argv []string, server, tool string, args map[string]any) (*mcp.CallToolResult, error) {
	var entry serverEntry
	found := false
	for _, path := range cfgPaths {
		raw := []byte(path)
		if !strings.HasPrefix(strings.TrimSpace(path), "{") {
			var err error
			if raw, err = os.ReadFile(path); err != nil {
				return nil, err
			}
		}
		var cfg struct {
			MCPServers map[string]serverEntry `json:"mcpServers"`
		}
		if err := json.Unmarshal(raw, &cfg); err != nil {
			return nil, err
		}
		if e, ok := cfg.MCPServers[server]; ok {
			entry, found = e, true
			break
		}
	}
	if !found && loadsUserSettings(argv) {
		entry, found = userServers()[server]
	}
	if allowed, limited := allowedServers(argv); limited && !allowed[server] {
		found = false
	}
	if !found {
		return nil, fmt.Errorf("server %q not in %s", server, strings.Join(cfgPaths, ", "))
	}
	var transport mcp.Transport
	if entry.Command != "" {
		cmd := exec.Command(entry.Command, entry.Args...)
		cmd.Env = os.Environ()
		for k, v := range entry.Env {
			cmd.Env = append(cmd.Env, k+"="+v)
		}
		transport = &mcp.CommandTransport{Command: cmd}
	} else {
		token := strings.TrimPrefix(entry.Headers["Authorization"], "Bearer ")
		transport = &mcp.StreamableClientTransport{
			Endpoint: entry.URL, HTTPClient: &http.Client{Transport: bearer{token}}, DisableStandaloneSSE: true, MaxRetries: -1,
		}
	}
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	sess, err := mcp.NewClient(&mcp.Implementation{Name: "fake", Version: "1"}, nil).Connect(ctx, transport, nil)
	if err != nil {
		return nil, err
	}
	defer sess.Close()
	if tool == "finish_step" {
		// A Space grant ends its step through state step.finish; a plain run still has finish_step.
		if listed, err := sess.ListTools(ctx, nil); err == nil && !slices.ContainsFunc(listed.Tools, func(t *mcp.Tool) bool { return t.Name == "finish_step" }) {
			tool, args = "state", map[string]any{"action": "step.finish", "args": args}
		}
	}
	res, err := sess.CallTool(ctx, &mcp.CallToolParams{Name: tool, Arguments: args})
	if err != nil {
		return nil, err
	}
	if res.IsError {
		return res, fmt.Errorf("tool error: %s", toolText(res))
	}
	return res, nil
}

// CallTool writes the draft a refused done finish names, as the agent would.
func CallTool(prompt string, cfgPaths []string, server, tool string, args map[string]any) error {
	_, err := callTool([]byte(prompt), cfgPaths, nil, server, tool, args)
	return err
}

func toolText(res *mcp.CallToolResult) string {
	var parts []string
	for _, c := range res.Content {
		if t, ok := c.(*mcp.TextContent); ok {
			parts = append(parts, t.Text)
		}
	}
	return strings.Join(parts, " ")
}

func finishStatus(tool string, args map[string]any) (string, bool) {
	if tool == "state" {
		if action, _ := args["action"].(string); action != "step.finish" {
			return "", false
		}
		inner, _ := args["args"].(map[string]any)
		args = inner
	} else if tool != "finish_step" {
		return "", false
	}
	status, _ := args["status"].(string)
	return status, true
}

// recordMCPResult keeps a scripted tool call's result as <dir>/mcp-<tool>-<n>.json, named by action
// for state calls.
func recordMCPResult(dir, tool string, args map[string]any, res *mcp.CallToolResult) {
	if action, _ := args["action"].(string); tool == "state" && action != "" {
		tool = action
	}
	var v any = res.StructuredContent
	if res.IsError {
		v = map[string]any{"isError": true, "text": toolText(res)}
	} else if v == nil || len(res.Content) > 1 {
		v = res.Content // extra blocks carry what the structured reply does not
	}
	raw, err := json.Marshal(v)
	if err != nil {
		return
	}
	n := nextCount(dir, "mcp-"+tool)
	writeFile(filepath.Join(dir, fmt.Sprintf("mcp-%s-%d.json", tool, n)), raw) // atomic: readers poll for the file
}

type echoArgs struct {
	Text string `json:"text" jsonschema:"Text to echo back."`
}

type noArgs struct{}

// runFakeMCP serves a stdio MCP server with two tools, for user MCP server tests.
func runFakeMCP() int {
	srv := mcp.NewServer(&mcp.Implementation{Name: "fake-mcp", Version: "1"}, nil)
	mcp.AddTool(srv, &mcp.Tool{Name: "echo", Description: "Echo the text back.\nSecond line."},
		func(_ context.Context, _ *mcp.CallToolRequest, a echoArgs) (*mcp.CallToolResult, any, error) {
			return &mcp.CallToolResult{Content: []mcp.Content{&mcp.TextContent{Text: a.Text}}}, nil, nil
		})
	mcp.AddTool(srv, &mcp.Tool{Name: "ping", Description: "Answer pong."},
		func(_ context.Context, _ *mcp.CallToolRequest, _ noArgs) (*mcp.CallToolResult, any, error) {
			return &mcp.CallToolResult{Content: []mcp.Content{&mcp.TextContent{Text: "pong"}}}, nil, nil
		})
	if err := srv.Run(context.Background(), &mcp.StdioTransport{}); err != nil {
		fmt.Fprintln(os.Stderr, "fake-mcp:", err)
		return 1
	}
	return 0
}
