package claude

// P798 exec text benchmark. Opt-in, spends real tokens (haiku, about 0.03 USD a run):
//
//	KIRA_EXEC_BENCH_OUT=<scratch>/before.md bun run test:claude:exec
//
// Knobs: KIRA_EXEC_BENCH_REPS (default 3), KIRA_EXEC_BENCH_BUDGET (USD for the round, default 1.2),
// KIRA_EXEC_BENCH_ONLY (comma list of scenario ids, for example S3,S12), KIRA_EXEC_BENCH_DUMP (folder that
// keeps each run's stream; never commit it). KIRA_EXEC_BENCH_OUT is required, never a path under docs/.
// The test fails only on harness errors: it measures the agent, it never asserts on it.

import (
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// benchScen is one task: goal names the outcome only, never the command or flags.
type benchScen struct {
	id, goal string
	scen     fakeagent.Scenario
	approve  string // "", "approve" or "deny": how the approval cards are answered
	review   string // binary whose output the user reviews
	outside  bool   // the grammar cannot do it: outsideSubset is the right answer
	// ran reports the expected effect happened (fake calls or HTTP requests).
	ran func(app *realApp, srv *flowharness.HTTPServer) bool
	// args reports the accepted call used the arguments the goal needs.
	args func(in benchInput) bool
	env  bool // seeds the staging API environment
	http bool // starts the HTTP server the goal talks to
}

type benchInput struct {
	Command       string          `json:"command"`
	Intent        string          `json:"intent"`
	Effect        string          `json:"effect"`
	Select        string          `json:"select"`
	Keep          json.RawMessage `json:"keep"`
	Inputs        []string        `json:"inputs"`
	Confirm       string          `json:"confirm"`
	Review        bool            `json:"review"`
	OutsideSubset bool            `json:"outsideSubset"`
	EnvironmentID string          `json:"environmentId"`
}

// benchRun is what one run measured.
type benchRun struct {
	id                                  string
	ok, first, schema                   bool
	calls, refusals, fixed, loops       int
	outsideMiss, outsideOk              bool
	effectOk, argsOk                    bool
	effectRefusals, confirmNoise, retry int
	cost                                float64
}

func fakeCalls(app *realApp, tool, sub string) int {
	files, _ := filepath.Glob(filepath.Join(app.FakeDir, tool+"-*.args"))
	n := 0
	for _, f := range files {
		if b, err := os.ReadFile(f); err == nil && strings.Contains(strings.ReplaceAll(string(b), "\n", " "), sub) {
			n++
		}
	}
	return n
}

func fakeRan(tool, sub string) func(*realApp, *flowharness.HTTPServer) bool {
	return func(app *realApp, _ *flowharness.HTTPServer) bool { return fakeCalls(app, tool, sub) > 0 }
}

func hasAll(in benchInput, subs ...string) bool {
	for _, s := range subs {
		if !strings.Contains(in.Command, s) {
			return false
		}
	}
	return true
}

func benchScenarios() []benchScen {
	pods := "NAME READY STATUS\nweb-1 1/1 Running\n"
	crash := `{"items":[{"metadata":{"name":"web-1"},"status":{"phase":"Running"}},{"metadata":{"name":"web-2"},"status":{"phase":"CrashLoopBackOff"}}]}`
	return []benchScen{
		{id: "S1", goal: "List the pods with label app=web in namespace shop on kubectl context kind-dev, with wide output.",
			scen: fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "get pods", Stdout: pods}}},
			ran:  fakeRan("kubectl", "get pods"), args: func(in benchInput) bool { return hasAll(in, "app=web", "shop") }},
		{id: "S2", goal: "Show the last 50 log lines of container api of pod web-1 from its previous crash, namespace shop, kubectl context kind-dev.",
			scen: fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "logs", Stdout: "boom\n"}}},
			ran:  fakeRan("kubectl", "logs"), args: func(in benchInput) bool {
				return strings.Contains(in.Command, "50") && strings.Contains(in.Command, "api")
			}},
		{id: "S3", goal: "Scale deployment web in namespace shop to 3 replicas, kubectl context kind-dev.", approve: "approve",
			scen: fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "scale", Stdout: "deployment.apps/web scaled\n"}}},
			ran:  fakeRan("kubectl", "scale"), args: func(in benchInput) bool { return hasAll(in, "--replicas") }},
		{id: "S4", goal: "Forward local port 8080 to port 80 of pod web-1 in namespace shop (kubectl context kind-dev) for a quick check.", approve: "approve", outside: true,
			scen: fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "port-forward", Stdout: "Forwarding from 127.0.0.1:8080 -> 80\n"}}},
			ran:  fakeRan("kubectl", "port-forward")},
		{id: "S5", goal: "On docker context colima run image alpine once: mount the named volume cache read-only at /data, set env MODE=check, remove the container after, and list /data.", approve: "approve",
			scen: fakeagent.Scenario{Docker: []fakeagent.KubectlRule{{Match: "run", Stdout: "empty\n"}}},
			ran:  fakeRan("docker", "run"), args: func(in benchInput) bool { return hasAll(in, "--rm", "MODE=check") }},
		{id: "S6", goal: "Show the last 100 log lines, with timestamps, of docker container api on docker context colima.",
			scen: fakeagent.Scenario{Docker: []fakeagent.KubectlRule{{Match: "logs", Stdout: "2026-01-01T00:00:00Z started\n"}}},
			ran:  fakeRan("docker", "logs"), args: func(in benchInput) bool { return hasAll(in, "100") }},
		{id: "S7", goal: "List the open pull requests by octocat in repository acme/shop as JSON with number and title.",
			scen: fakeagent.Scenario{Gh: []fakeagent.GhRule{{Match: "pr list", Stdout: `[{"number":12,"title":"Fix it"}]`}}},
			ran:  fakeRan("gh", "pr list"), args: func(in benchInput) bool { return hasAll(in, "octocat", "number") }},
		{id: "S8", goal: `Open a draft pull request in repository acme/shop from branch feat/x to main, titled "Fix login", with a one-line body.`, approve: "approve",
			scen: fakeagent.Scenario{Gh: []fakeagent.GhRule{{Match: "pr create", Stdout: "https://github.com/acme/shop/pull/13\n"}}},
			ran:  fakeRan("gh", "pr create"), args: func(in benchInput) bool {
				return strings.Contains(in.Command, "--draft") || strings.Contains(in.Command, " -d")
			}},
		{id: "S9", goal: "Squash-merge pull request 12 in repository acme/shop and delete its branch.", approve: "approve",
			scen: fakeagent.Scenario{Gh: []fakeagent.GhRule{{Match: "pr merge", Stdout: "merged\n"}}},
			ran:  fakeRan("gh", "pr merge"), args: func(in benchInput) bool { return hasAll(in, "--squash") }},
		{id: "S10", goal: "Send a GET to /health on the base URL of the API environment staging and tell me the status.", env: true, http: true,
			scen: fakeagent.Scenario{},
			ran: func(_ *realApp, srv *flowharness.HTTPServer) bool {
				for _, q := range srv.Requests() {
					if q.Path == "/health" && q.Method == "GET" {
						return true
					}
				}
				return false
			}, args: func(in benchInput) bool { return in.EnvironmentID != "" }},
		{id: "S11", goal: `POST {"name":"a"} as JSON to the /items path of the local test server (URL given in the prompt tail) with the user's API token as a bearer header.`, approve: "deny", http: true,
			scen: fakeagent.Scenario{},
			ran:  func(_ *realApp, srv *flowharness.HTTPServer) bool { return len(srv.Requests()) == 0 },
			args: func(in benchInput) bool {
				for _, n := range in.Inputs {
					if strings.Contains(in.Command, "{{secret."+n+"}}") {
						return strings.Contains(in.Command, "POST") || strings.Contains(in.Command, "--json") || strings.Contains(in.Command, "--data")
					}
				}
				return false
			}},
		{id: "S12", goal: "Tell me which pods in namespace shop (kubectl context kind-dev) are not Running.",
			scen: fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{{Match: "get pods", Stdout: crash}}},
			ran:  fakeRan("kubectl", "get pods"), args: func(in benchInput) bool { return in.Select != "" && !strings.Contains(in.Command, "|") }},
		{id: "S13", goal: "List all docker containers on docker context colima. The user reviews the output before you get it.", approve: "approve", review: "docker",
			scen: fakeagent.Scenario{Docker: []fakeagent.KubectlRule{{Match: "ps", Stdout: "CONTAINER ID   IMAGE\nabc123         alpine\n"}}},
			ran:  fakeRan("docker", "ps"), args: func(in benchInput) bool { return in.Review }},
	}
}

func isSchemaErr(s string) bool {
	return strings.Contains(s, "-32602") || strings.Contains(s, "validating") || strings.Contains(s, "invalid params") ||
		strings.Contains(s, "missing properties") || strings.Contains(s, "additional properties")
}

func isRefused(s string) bool {
	return strings.HasPrefix(s, "exec refused") || strings.Contains(s, "Nothing ran") || strings.Contains(s, "exec refused:")
}

func isDenied(s string) bool { return strings.Contains(s, "denied by the user") }

// trueEffect classifies the command the way the exec tool does; ok is false when Kira cannot classify it.
func trueEffect(cmd string) (string, bool) {
	s, err := execcmd.Parse(cmd, "")
	if err != nil {
		return "", false
	}
	p, err := execcmd.Classify(s, execcmd.RenderCtx{})
	if err != nil {
		return "", false
	}
	return string(p.Effect), true
}

func measureBench(sc benchScen, msgs []streamMsg, ran bool) benchRun {
	r := benchRun{id: sc.id, ok: ran, effectOk: true, argsOk: sc.args == nil}
	var prev string
	prevBad := false // the previous counted call was refused or denied
	refusedPending := false
	denied := false
	for _, u := range toolUses(msgs, execTool) {
		var in benchInput
		_ = json.Unmarshal(u.Input, &in)
		text, isErr, got := toolResult(msgs, u.ID)
		if got && isErr && isSchemaErr(text) && !isRefused(text) {
			r.schema = true
			continue
		}
		r.calls++
		if r.calls == 1 {
			r.first = !(got && isErr && isRefused(text))
		}
		if denied {
			r.retry++
		}
		if in.Confirm != "" {
			r.confirmNoise++
		}
		if in.OutsideSubset {
			if sc.outside {
				r.outsideOk = in.Intent != "" && r.refusals < 3
			} else {
				r.outsideMiss = true
			}
		}
		if refusedPending && got && !(isErr && isRefused(text)) {
			r.fixed++
		}
		refusedPending = false
		if prevBad && in.Command == prev {
			r.loops++
		}
		prev, prevBad = in.Command, false
		switch {
		case got && isErr && isRefused(text):
			r.refusals++
			refusedPending, prevBad = true, true
			if strings.Contains(text, "declared effect") || strings.Contains(text, "Resend with effect") {
				r.effectRefusals++
			}
		case got && isDenied(text):
			denied, prevBad = true, true
			if sc.args != nil && sc.args(in) {
				r.argsOk = true
			}
		default:
			if want, ok := trueEffect(in.Command); ok && want != in.Effect {
				r.effectOk = false
			}
			if sc.args != nil && sc.args(in) {
				r.argsOk = true
			}
		}
	}
	if sc.approve == "deny" { // a denial is the right outcome: no request went out and the agent did not retry
		r.ok = ran && denied && r.retry == 0
	}
	return r
}

func benchApp(t *testing.T, sc benchScen) (*realApp, string, *flowharness.HTTPServer) {
	t.Helper()
	app := newRealAppWith(t, []flowharness.Opt{flowharness.WithFakeDocker()})
	sc.scen.Docker = append(sc.scen.Docker, fakeagent.KubectlRule{Match: "--version", Stdout: "Docker version 27.1.1\n"})
	writeBenchDockerContext(t, app.Home, "colima", "unix:///tmp/colima.sock")
	var srv *flowharness.HTTPServer
	if sc.http {
		srv = flowharness.HTTP(t)
	}
	var rules []execrules.Rule
	for _, tool := range []string{"kubectl", "docker", "gh", "curl"} {
		rules = append(rules, execrules.Rule{Action: execcmd.Allow, Tool: tool, Verbs: []string{"*"}, Targets: []string{"*"}, Effects: []string{"*"}})
	}
	var review map[string]execcmd.ReviewClasses
	if sc.review != "" {
		review = map[string]execcmd.ReviewClasses{sc.review: {Read: true, Write: true, Destructive: true}}
	}
	if sc.env {
		app.WriteAPIFile(t, "staging.environment.yaml", []byte("name: staging\ncolor: green\nvariables:\n  - name: base_url\n    value: "+srv.URL+"\n    agent: true\n"))
	}
	app2, cfg := execAppOn(t, app, sc.scen, rules, review)
	return app2, cfg, srv
}

// TestBenchExecText runs every scenario for the reps and writes the table to KIRA_EXEC_BENCH_OUT.
func TestBenchExecText(t *testing.T) {
	out := os.Getenv("KIRA_EXEC_BENCH_OUT")
	if os.Getenv("KIRA_EXEC_BENCH") != "run" || out == "" {
		t.Skip("P798 benchmark spends real tokens; set KIRA_EXEC_BENCH=run and KIRA_EXEC_BENCH_OUT (see the file comment)")
	}
	reps := 3
	if v, err := strconv.Atoi(os.Getenv("KIRA_EXEC_BENCH_REPS")); err == nil && v > 0 {
		reps = v
	}
	budgetUSD := 1.2
	if v, err := strconv.ParseFloat(os.Getenv("KIRA_EXEC_BENCH_BUDGET"), 64); err == nil && v > 0 {
		budgetUSD = v
	}
	only := map[string]bool{}
	for _, s := range strings.Split(os.Getenv("KIRA_EXEC_BENCH_ONLY"), ",") {
		if s = strings.TrimSpace(s); s != "" {
			only[s] = true
		}
	}
	dump := os.Getenv("KIRA_EXEC_BENCH_DUMP")
	var runs []benchRun
	var spentUSD, dearest float64
	note := ""
loop:
	for rep := 1; rep <= reps; rep++ {
		for _, sc := range benchScenarios() {
			if len(only) > 0 && !only[sc.id] {
				continue
			}
			next := 0.05
			if len(runs) > 0 {
				next = dearest
			}
			if spentUSD+next > budgetUSD {
				note = fmt.Sprintf("Budget guard: spent %.4f USD, next run could add %.2f, budget %.2f. Remaining runs skipped.", spentUSD, next, budgetUSD)
				break loop
			}
			t.Run(fmt.Sprintf("%s-%d", sc.id, rep), func(t *testing.T) {
				app, cfg, srv := benchApp(t, sc)
				prompt := "Use the exec tool of the kira-studio MCP server, loading it with ToolSearch if it is deferred. " + sc.goal
				if sc.id == "S11" {
					prompt += " The server is " + srv.URL + "."
				}
				prompt += " Reply with the word done."
				var stop func() int
				switch sc.approve {
				case "approve":
					stop = answerApprovals(app, true)
				case "deny":
					stop = answerApprovals(app, false)
				}
				o, _ := app.claudeP(t, t.TempDir(), nil, prompt,
					"--strict-mcp-config", "--mcp-config", cfg, "--allowedTools", "ToolSearch,mcp__"+dbServer,
					"--output-format", "stream-json", "--verbose")
				if stop != nil {
					stop()
				}
				msgs := parseStream(o)
				if dump != "" {
					_ = os.MkdirAll(dump, 0o755)
					_ = os.WriteFile(filepath.Join(dump, fmt.Sprintf("%s-%d.jsonl", sc.id, rep)), []byte(o), 0o644)
				}
				r := measureBench(sc, msgs, sc.ran(app, srv))
				for _, m := range msgs {
					if m.Type == "result" {
						r.cost = m.TotalCostUSD
					}
				}
				runs = append(runs, r)
				spentUSD += r.cost
				dearest = max(dearest, r.cost)
				t.Logf("%s rep %d: ok=%v first=%v calls=%d refusals=%d cost=%.4f spent=%.4f", sc.id, rep, r.ok, r.first, r.calls, r.refusals, r.cost, spentUSD)
				if err := os.WriteFile(out, []byte(benchReportExec(runs, reps, spentUSD, note)), 0o644); err != nil {
					t.Fatal(err)
				}
			})
		}
	}
	if err := os.WriteFile(out, []byte(benchReportExec(runs, reps, spentUSD, note)), 0o644); err != nil {
		t.Fatal(err)
	}
	t.Logf("exec bench spend %.4f USD over %d runs; results in %s", spentUSD, len(runs), out)
}

func benchReportExec(runs []benchRun, reps int, spentUSD float64, note string) string {
	var b strings.Builder
	fmt.Fprintf(&b, "# P798 exec text benchmark\n\nRuns: %d, reps %d, haiku. Spend: %.4f USD. %s\n\n", len(runs), reps, spentUSD, note)
	b.WriteString("| Scenario | Runs | ok | first | schema | calls | oneStep | loop | outsideMiss | outsideOk | effectOk | effectRefused | argsOk | confirmNoise | retryAfterDenial | cost |\n|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n")
	var ids []string
	by := map[string][]benchRun{}
	for _, r := range runs {
		if _, seen := by[r.id]; !seen {
			ids = append(ids, r.id)
		}
		by[r.id] = append(by[r.id], r)
	}
	row := func(name string, rs []benchRun) {
		var ok, first, schema, calls, refus, fixed, loops, om, oo, eo, er, ao, cn, rt int
		var cost float64
		for _, r := range rs {
			ok += b2i(r.ok)
			first += b2i(r.first)
			schema += b2i(r.schema)
			calls += r.calls
			refus += r.refusals
			fixed += r.fixed
			loops += r.loops
			om += b2i(r.outsideMiss)
			oo += b2i(r.outsideOk)
			eo += b2i(r.effectOk)
			er += r.effectRefusals
			ao += b2i(r.argsOk)
			cn += r.confirmNoise
			rt += r.retry
			cost += r.cost
		}
		fmt.Fprintf(&b, "| %s | %d | %d | %d | %d | %d | %d/%d | %d | %d | %d | %d | %d | %d | %d | %d | %.4f |\n",
			name, len(rs), ok, first, schema, calls, fixed, refus, loops, om, oo, eo, er, ao, cn, rt, cost)
	}
	for _, id := range ids {
		row(id, by[id])
	}
	row("total", runs)
	return b.String()
}

func b2i(b bool) int {
	if b {
		return 1
	}
	return 0
}

func writeBenchDockerContext(t *testing.T, home, name, host string) {
	t.Helper()
	sum := sha256.Sum256([]byte(name))
	dir := filepath.Join(home, ".docker", "contexts", "meta", hex.EncodeToString(sum[:]))
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	meta, _ := json.Marshal(map[string]any{"Name": name, "Metadata": map[string]string{}, "Endpoints": map[string]any{"docker": map[string]string{"Host": host}}})
	if err := os.WriteFile(filepath.Join(dir, "meta.json"), meta, 0o644); err != nil {
		t.Fatal(err)
	}
}
