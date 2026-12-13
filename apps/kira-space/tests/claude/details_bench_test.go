package claude

// Details benchmark harness; KIRA_BENCH_OUT is required, results never go to a default path.

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/google/jsonschema-go/jsonschema"
	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

const (
	benchFixtures = "testdata/details-bench"
	benchRunCap   = 0.5
)

// benchSetup, when set, builds a run's tool surface in place of the spike's (see spikeRun.setup).
var benchSetup func(*testing.T, *spikeRun, spikeFlow) (string, []string, func())

var benchRunCapUSD float64

func benchRoleOf(flow string) string {
	switch flow {
	case "F2", "F3", "F3b":
		return "run-proof"
	case "F4", "F6":
		return "orchestrator"
	}
	return "run"
}

// benchBaseline is tools-baseline.json: per role and MCP server, the tools as the client sees them.
type benchBaseline struct {
	Roles     map[string]map[string][]*mcp.Tool `json:"roles"`
	FinishAck string                            `json:"finishAck"`
}

func loadBenchBaseline(t *testing.T) benchBaseline {
	t.Helper()
	var b benchBaseline
	if err := json.Unmarshal(mustRead(t, filepath.Join(benchFixtures, "tools-baseline.json")), &b); err != nil {
		t.Fatal(err)
	}
	return b
}

// benchArmSetups are the registered arms: T serves the frozen tools, R the real agentmcp.Server
// over the task folder.
var benchArmSetups = map[string]func(*testing.T, benchBaseline) func(*testing.T, *spikeRun, spikeFlow) (string, []string, func()){
	"T": benchSetupT,
}

// benchDraftPath is the stage's draft relative to the task folder, as arm R's prompt names it.
const benchDraftPath = "handovers/draft-implement.md"

// benchSpaceR backs arm R's server: step.finish reads the stage's draft as the board does (ade is
// not importable here).
type benchSpaceR struct {
	*spikeSpace
	draft string
}

func textResult(v any) (*mcp.CallToolResult, error) {
	raw, err := json.Marshal(v)
	if err != nil {
		return nil, err
	}
	// The frozen tools declare an output schema: the client rejects replies without structured
	// content.
	return &mcp.CallToolResult{Content: []mcp.Content{&mcp.TextContent{Text: string(raw)}}, StructuredContent: v}, nil
}

func errResult(msg string) *mcp.CallToolResult {
	return &mcp.CallToolResult{IsError: true, Content: []mcp.Content{&mcp.TextContent{Text: msg}}}
}

// benchSetupT serves the flow role's frozen tools; spike stubs answer the calls T flows make, any
// other tool errors.
func benchSetupT(_ *testing.T, base benchBaseline) func(*testing.T, *spikeRun, spikeFlow) (string, []string, func()) {
	return func(t *testing.T, r *spikeRun, fl spikeFlow) (string, []string, func()) {
		role := base.Roles[benchRoleOf(fl.id)]
		if role == nil {
			t.Fatalf("baseline has no role for %s", fl.id)
		}
		handlers := map[string]mcp.ToolHandler{
			"task_info": func(ctx context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
				var a struct {
					Repo, Branch      string
					WaitSeconds       int
					IncludeRegistered bool
				}
				if err := json.Unmarshal(req.Params.Arguments, &a); err != nil {
					return errResult(err.Error()), nil
				}
				if (a.Repo == "") != (a.Branch == "") {
					return errResult("repo and branch go together; give both or neither."), nil
				}
				var br *spikeBranchInfo
				if a.Repo != "" {
					st, _ := r.space.BranchStatus(ctx, "", a.Repo, a.Branch, time.Duration(a.WaitSeconds)*time.Second)
					br = &st
				}
				info, _ := r.space.TaskInfo(ctx, "", a.IncludeRegistered)
				return textResult(struct {
					agentmcp.TaskInfo
					Branch *spikeBranchInfo `json:"branch,omitempty"`
				}{info, br})
			},
			"finish_step": func(_ context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
				var a struct {
					Status, Summary, Reason string
				}
				if err := json.Unmarshal(req.Params.Arguments, &a); err != nil {
					return errResult(err.Error()), nil
				}
				r.finishes = append(r.finishes, agentmcp.Finish{Status: a.Status, Summary: a.Summary, Reason: a.Reason})
				return &mcp.CallToolResult{Content: []mcp.Content{&mcp.TextContent{Text: base.FinishAck}}}, nil
			},
			"list_tasks": func(ctx context.Context, _ *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
				res, _ := r.space.ListTasks(ctx, agentmcp.SpaceCall{}, frozenListTasksArgs{})
				return textResult(res)
			},
			"task_chain": func(ctx context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
				var a frozenTaskChainArgs
				if err := json.Unmarshal(req.Params.Arguments, &a); err != nil {
					return errResult(err.Error()), nil
				}
				res, _ := r.space.TaskChain(ctx, agentmcp.SpaceCall{}, a)
				return textResult(res)
			},
			"create_task": func(ctx context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
				var a agentmcp.CreateTaskArgs
				if err := json.Unmarshal(req.Params.Arguments, &a); err != nil {
					return errResult(err.Error()), nil
				}
				res, _ := r.space.SpawnTask(ctx, agentmcp.SpaceCall{}, a)
				return textResult(res)
			},
			"proof_save": func(ctx context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
				var a spikeSaveArgs
				if err := json.Unmarshal(req.Params.Arguments, &a); err != nil {
					return errResult(err.Error()), nil
				}
				res, out, err := r.studio.save(ctx, req, a)
				return studioReply(res, out, err)
			},
			"proof_list": func(ctx context.Context, req *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
				var a spikeListArgs
				if err := json.Unmarshal(req.Params.Arguments, &a); err != nil {
					return errResult(err.Error()), nil
				}
				res, out, err := r.studio.list(ctx, req, a)
				return studioReply(res, out, err)
			},
		}
		servers := map[string]any{}
		var closers []func()
		for name, tools := range role {
			srv := mcp.NewServer(&mcp.Implementation{Name: name, Version: "frozen"}, nil)
			for _, tl := range tools {
				h := handlers[tl.Name]
				if h == nil {
					tn := tl.Name
					h = func(context.Context, *mcp.CallToolRequest) (*mcp.CallToolResult, error) {
						return errResult(tn + " is not available in this benchmark run."), nil
					}
				}
				srv.AddTool(tl, h)
			}
			ts := httptest.NewServer(mcp.NewStreamableHTTPHandler(func(*http.Request) *mcp.Server { return srv }, &mcp.StreamableHTTPOptions{Stateless: true}))
			closers = append(closers, ts.Close)
			servers[name] = map[string]any{"type": "http", "url": ts.URL}
		}
		cfg := filepath.Join(r.root, "mcp.json")
		raw, _ := json.Marshal(map[string]any{"mcpServers": servers})
		if err := os.WriteFile(cfg, raw, 0o600); err != nil {
			t.Fatal(err)
		}
		return cfg, nil, func() {
			for _, c := range closers {
				c()
			}
			r.studio.close()
		}
	}
}

func studioReply(res *mcp.CallToolResult, out any, err error) (*mcp.CallToolResult, error) {
	if err != nil {
		return nil, err
	}
	if res != nil {
		return res, nil
	}
	return textResult(out)
}

// TestDetailsBench runs the requested flows on the registered arms and writes the comparison.
func TestDetailsBench(t *testing.T) {
	out := os.Getenv("KIRA_BENCH_OUT")
	if os.Getenv("KIRA_BENCH") != "run" || out == "" {
		t.Skip("P643 benchmark spends real tokens; set KIRA_BENCH=run and KIRA_BENCH_OUT (see the file comment)")
	}
	if _, err := exec.LookPath("claude"); err != nil {
		t.Skip("no claude on PATH")
	}
	base := loadBenchBaseline(t)
	list := func(env, def string) []string {
		v := os.Getenv(env)
		if v == "" {
			v = def
		}
		var s []string
		for _, f := range strings.Split(v, ",") {
			if f = strings.TrimSpace(f); f != "" {
				s = append(s, f)
			}
		}
		return s
	}
	var registered []string
	for a := range benchArmSetups {
		registered = append(registered, a)
	}
	slices.Sort(registered)
	arms := list("KIRA_BENCH_ARMS", strings.Join(registered, ","))
	for _, a := range arms {
		if benchArmSetups[a] == nil {
			t.Fatalf("arm %q is not registered; registered: %v", a, registered)
		}
	}
	flows := list("KIRA_BENCH_FLOWS", "F1")
	reps := 3
	if v, err := strconv.Atoi(os.Getenv("KIRA_BENCH_REPS")); err == nil && v > 0 {
		reps = v
	}
	budget := 1.5
	if v, err := strconv.ParseFloat(os.Getenv("KIRA_BENCH_BUDGET"), 64); err == nil && v > 0 {
		budget = v
	}

	benchRunCapUSD = benchRunCap
	defer func() { benchRunCapUSD, benchSetup = 0, nil }()
	home := spikeHome(t)

	var recs []spikeRec
	var spent float64
	note := ""
	planned := len(flows) * len(arms) * reps
loop:
	for rep := 1; rep <= reps; rep++ {
		for _, id := range flows {
			fl := benchFlow(id)
			for _, arm := range arms {
				// The first run may cost the cap; later ones are bounded by the dearest seen.
				next := benchRunCap
				if len(recs) > 0 {
					next = 0
					for _, r := range recs {
						next = max(next, r.Cost)
					}
				}
				if spent+next > budget {
					note = fmt.Sprintf("Budget guard: spent %.4f USD, next run could add %.2f, budget %.2f. Remaining runs skipped.", spent, next, budget)
					break loop
				}
				benchSetup = benchArmSetups[arm](t, base)
				var rec spikeRec
				if benchMultiPass(id) {
					var passes []spikeRec
					rec, passes = executePasses(t, home, fl, arm, claudeModel, rep)
					for i, p := range passes { // per-pass records feed the crossover table
						p.Flow = fmt.Sprintf("%s#%d", id, i+1)
						recs = append(recs, p)
					}
				} else {
					rec = execute(t, home, fl, arm, claudeModel, rep)
				}
				spent += rec.Cost
				recs = append(recs, rec)
				t.Logf("%s %s #%d pass=%v cost=%.4f turns=%d spent=%.4f %s", rec.Flow, rec.Arm, rec.Rep, rec.Pass, rec.Cost, rec.Turns, spent, rec.Why)
				if err := os.WriteFile(out, []byte(benchReport(recs, flows, arms, spent, planned, note)), 0o644); err != nil {
					t.Fatal(err)
				}
			}
		}
	}
	if err := os.WriteFile(out, []byte(benchReport(recs, flows, arms, spent, planned, note)), 0o644); err != nil {
		t.Fatal(err)
	}
	t.Logf("benchmark spend %.4f USD over %d runs; results in %s", spent, len(recs), out)
}

// A metric whose median gap is below the larger run-to-run range is inconclusive.
func benchReport(recs []spikeRec, flows, arms []string, spent float64, planned int, note string) string {
	var b strings.Builder
	runs := 0
	for _, r := range recs {
		if !strings.Contains(r.Flow, "#") { // per-pass records are parts of a run
			runs++
		}
	}
	fmt.Fprintf(&b, "# P643 benchmark\n\nRuns: %d of %d planned, %s. Spend: %.4f USD. %s\n\n", runs, planned, claudeModel, spent, note)
	b.WriteString("| Flow | Arm | Pass | Cost USD (median) | Final context (median) | Turns (median) | Failed edit-path + retries (mean) |\n|---|---|---|---|---|---|---|\n")
	agg := map[string]spikeAgg{}
	for _, f := range flows {
		for _, a := range arms {
			g := spikeAggregate(recs, f, a, claudeModel)
			agg[f+"/"+a] = g
			if g.runs == 0 {
				continue
			}
			fe := make([]float64, len(g.failed))
			for i := range fe {
				fe[i] = g.failed[i] + g.retr[i]
			}
			fmt.Fprintf(&b, "| %s | %s | %d of %d | %.4f | %.0f | %.0f | %.2f |\n", f, a, g.pass, g.runs, median(g.cost), median(g.cf), median(g.turns), mean(fe))
		}
	}
	if slices.Contains(arms, "T") && slices.Contains(arms, "R") {
		b.WriteString("\n### Gate, R over T\n\n| Flow | Cost R/T | Context R/T | Pass R vs T | Failed + retries R vs T | Verdict |\n|---|---|---|---|---|---|\n")
		for _, f := range flows {
			t, r := agg[f+"/T"], agg[f+"/R"]
			if t.runs == 0 || r.runs == 0 {
				continue
			}
			cost, ctx := median(r.cost)/median(t.cost), median(r.cf)/median(t.cf)
			ok := cost <= benchCostBound(f) && ctx <= benchCtxBound(f) && r.pass >= t.pass && fails(r) <= fails(t)
			verdict := "pass"
			if benchMultiPass(f) { // new flows: bounds shown for information
				verdict = "informational, not gated"
			} else if !ok {
				verdict = "fail"
				if inconclusive(t.cost, r.cost) || inconclusive(t.cf, r.cf) {
					verdict = "fail, inconclusive: Opus review of the raw runs"
				}
			}
			fmt.Fprintf(&b, "| %s | %.2f (max %.2f) | %.2f (max %.2f) | %d vs %d | %.2f vs %.2f | %s |\n", f, cost, benchCostBound(f), ctx, benchCtxBound(f), r.pass, t.pass, fails(r), fails(t), verdict)
		}
	}
	b.WriteString(benchPassTable(recs, flows, arms))
	b.WriteString("\n### Runs\n\n| Flow | Arm | Rep | Pass | Cost | Turns | Why |\n|---|---|---|---|---|---|---|\n")
	for _, r := range recs {
		fmt.Fprintf(&b, "| %s | %s | %d | %s | %.4f | %d | %s |\n", r.Flow, r.Arm, r.Rep, yn(r.Pass), r.Cost, r.Turns, strings.ReplaceAll(r.Why, "|", "/"))
	}
	return b.String()
}

func benchCostBound(flow string) float64 {
	switch flow {
	case "F1":
		return 1.35
	case "F6":
		return 1.40
	}
	return 1.2
}

func benchCtxBound(flow string) float64 {
	switch flow {
	case "F5":
		return 1.0
	case "F6":
		return 1.08
	}
	return 1.05
}

func fails(g spikeAgg) float64 {
	fe := make([]float64, len(g.failed))
	for i := range fe {
		fe[i] = g.failed[i] + g.retr[i]
	}
	return mean(fe)
}

func inconclusive(a, b []float64) bool {
	rng := func(v []float64) float64 {
		if len(v) == 0 {
			return 0
		}
		return slices.Max(v) - slices.Min(v)
	}
	gap := median(a) - median(b)
	if gap < 0 {
		gap = -gap
	}
	return gap < max(rng(a), rng(b))
}

// TestDetailsBenchFrozenServes checks, without claude or tokens, that arm T serves exactly the
// frozen tools.
func TestDetailsBenchFrozenServes(t *testing.T) {
	base := loadBenchBaseline(t)
	benchSetup = benchSetupT(t, base)
	defer func() { benchSetup = nil }()
	for _, flow := range []string{"F5", "F2", "F4"} {
		r := &spikeRun{t: t, flow: flow, arm: "T", lib: loadSpikeLib(t)}
		fl := flowByIDs(spikeFlows1b, flow)
		cfg, _, done := r.setup(t, fl)
		var conf struct {
			MCPServers map[string]struct {
				URL string `json:"url"`
			} `json:"mcpServers"`
		}
		if err := json.Unmarshal(mustRead(t, cfg), &conf); err != nil {
			t.Fatal(err)
		}
		for name, want := range base.Roles[benchRoleOf(flow)] {
			tools, err := listTools(t, conf.MCPServers[name].URL, nil)
			if err != nil {
				t.Fatal(err)
			}
			if len(tools) != len(want) {
				t.Fatalf("%s %s: %d tools, baseline %d", flow, name, len(tools), len(want))
			}
			for _, tl := range tools {
				i := slices.IndexFunc(want, func(w *mcp.Tool) bool { return w.Name == tl.Name })
				if i < 0 {
					t.Fatalf("%s %s: tool %s is not in the baseline", flow, name, tl.Name)
				}
				got, _ := json.Marshal(tl)
				exp, _ := json.Marshal(want[i])
				if !bytes.Equal(got, exp) {
					t.Fatalf("%s %s: tool %s differs from the baseline", flow, name, tl.Name)
				}
			}
		}
		cl := mcp.NewClient(&mcp.Implementation{Name: "check", Version: "1"}, nil)
		sess, err := cl.Connect(context.Background(), &mcp.StreamableClientTransport{Endpoint: conf.MCPServers["kira-space"].URL}, nil)
		if err != nil {
			t.Fatal(err)
		}
		call := func(tool string, args map[string]any) *mcp.CallToolResult {
			res, err := sess.CallTool(context.Background(), &mcp.CallToolParams{Name: tool, Arguments: args})
			if err != nil {
				t.Fatalf("%s: %v", tool, err)
			}
			return res
		}
		// The CLI refuses a reply without structured content that fits the tool's output schema.
		fitsSchema := func(tool string, args map[string]any) {
			i := slices.IndexFunc(base.Roles[benchRoleOf(flow)]["kira-space"], func(w *mcp.Tool) bool { return w.Name == tool })
			if i < 0 {
				return
			}
			res := call(tool, args)
			raw, _ := json.Marshal(base.Roles[benchRoleOf(flow)]["kira-space"][i].OutputSchema)
			var sc jsonschema.Schema
			if err := json.Unmarshal(raw, &sc); err != nil {
				t.Fatal(err)
			}
			rs, err := sc.Resolve(nil)
			if err != nil {
				t.Fatal(err)
			}
			var inst any
			b, _ := json.Marshal(res.StructuredContent)
			_ = json.Unmarshal(b, &inst)
			if res.IsError || res.StructuredContent == nil || rs.Validate(inst) != nil {
				t.Fatalf("%s %s: reply %s does not fit the output schema: %v", flow, tool, b, rs.Validate(inst))
			}
		}
		fitsSchema("task_info", map[string]any{})
		fitsSchema("task_info", map[string]any{"repo": "app", "branch": "feature/x"})
		fitsSchema("list_tasks", map[string]any{})
		fitsSchema("task_chain", map[string]any{"taskId": "c-billing"})
		if res := call("finish_step", map[string]any{"status": "done", "summary": "x"}); res.IsError || len(r.finishes) != 1 || r.finishes[0].Status != "done" {
			t.Fatalf("finish_step: %+v %v", res, r.finishes)
		}
		if !call("acquire_lease", map[string]any{}).IsError {
			t.Fatal("unstubbed tool answered")
		}
		_ = sess.Close()
		done()
	}
}

// benchBoardR is the real task board with finish flushes recorded, which the proof oracles need.
type benchBoardR struct {
	*ade.TaskBoard
	mu      sync.Mutex
	replies []string
}

func TestDetailsBenchBounds(t *testing.T) {
	for _, c := range []struct {
		flow            string
		cost, ctx       float64
		costMax, ctxMax float64
	}{
		{"F4", 0.93, 0.90, 1.2, 1.05},
		{"F5", 1.09, 0.97, 1.2, 1.0},
		{"F6", 1.36, 1.05, 1.40, 1.08},
		{"F1", 1.31, 0.99, 1.35, 1.05},
	} {
		if benchCostBound(c.flow) != c.costMax || benchCtxBound(c.flow) != c.ctxMax {
			t.Fatalf("%s bounds = %v %v, want %v %v", c.flow, benchCostBound(c.flow), benchCtxBound(c.flow), c.costMax, c.ctxMax)
		}
		if c.cost > c.costMax || c.ctx > c.ctxMax {
			t.Fatalf("%s measured %v %v exceeds its bounds", c.flow, c.cost, c.ctx)
		}
	}
}
