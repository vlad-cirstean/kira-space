package dbmcp

import (
	"context"
	"encoding/json"
	"math"
	"slices"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"
)

type budgetGit struct{ GitExec }

type (
	budgetOps     struct{ OpsControl }
	budgetScripts struct{ ScriptControl }
	budgetKept    struct{ KeptStore }
	budgetPrep    struct{ PreparedSink }
)

const (
	// toolListTokenBudget caps what a client loads on connect: instructions plus every tool, at
	// ceil(runes/3) tokens.
	toolListTokenBudget = 4659
	// gitScopeTokenBudget caps the git-only session list: exec with the auth-git grammar.
	gitScopeTokenBudget = 376
	toolDescriptionMax  = 300
)

// listTools connects an in-memory client to s's tool set.
func listTools(t *testing.T, s *Server) (*mcp.ClientSession, *mcp.ListToolsResult) {
	t.Helper()
	srv := s.buildMCPServer()
	ct, st := mcp.NewInMemoryTransports()
	ctx := context.Background()
	if _, err := srv.Connect(ctx, st, nil); err != nil {
		t.Fatal(err)
	}
	cs, err := mcp.NewClient(&mcp.Implementation{Name: "budget", Version: "0"}, nil).Connect(ctx, ct, nil)
	if err != nil {
		t.Fatal(err)
	}
	list, err := cs.ListTools(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	return cs, list
}

// TestToolListWithinBudget guards the full tool set (every feature on) against growth.
func TestToolListWithinBudget(t *testing.T) {
	s := &Server{cfg: Config{
		Ops: budgetOps{}, Scripts: budgetScripts{}, Kept: budgetKept{}, Prepared: budgetPrep{},
		Exec: &ExecConfig{Enabled: func() bool { return true }},
	}}
	cs, list := listTools(t, s)
	est := func(n int) int { return int(math.Ceil(float64(n) / 3)) }
	total := est(len([]rune(cs.InitializeResult().Instructions)))
	for _, tool := range list.Tools {
		if n := len([]rune(tool.Description)); n > toolDescriptionMax {
			t.Errorf("%s: description is %d chars, over %d", tool.Name, n, toolDescriptionMax)
		}
		schema, err := json.Marshal(tool.InputSchema)
		if err != nil {
			t.Fatal(err)
		}
		total += est(len([]rune(tool.Description))) + est(len(schema)) + est(len(tool.Name))
	}
	if total > toolListTokenBudget {
		t.Errorf("tool list is %d tokens, over the %d budget", total, toolListTokenBudget)
	}
	t.Logf("tool list: %d tools, %d tokens", len(list.Tools), total)
}

// A git-scope session lists no tool at all while git exec is not wired, never the full set.
func TestGitScopeFailsClosedWithoutGitExec(t *testing.T) {
	s := &Server{cfg: Config{
		Ops: budgetOps{}, Scripts: budgetScripts{}, Kept: budgetKept{},
		Exec: &ExecConfig{Enabled: func() bool { return true }},
	}}
	ct, st := mcp.NewInMemoryTransports()
	ctx := context.Background()
	if _, err := s.serverFor(ScopeGit).Connect(ctx, st, nil); err != nil {
		t.Fatal(err)
	}
	cs, err := mcp.NewClient(&mcp.Implementation{Name: "git", Version: "0"}, nil).Connect(ctx, ct, nil)
	if err != nil {
		t.Fatal(err)
	}
	list, err := cs.ListTools(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	if len(list.Tools) != 0 {
		t.Fatalf("git scope without git exec lists %d tools, want none", len(list.Tools))
	}
	if full := s.serverFor(ScopeFull); full == nil {
		t.Fatal("full scope lost its server")
	}
}

// TestGitScopeWithinBudget guards the git-only list every task session loads.
func TestGitScopeWithinBudget(t *testing.T) {
	s := &Server{cfg: Config{
		Sessions: &SessionTokens{},
		Exec:     &ExecConfig{Enabled: func() bool { return true }, Git: budgetGit{}},
	}}
	ct, st := mcp.NewInMemoryTransports()
	ctx := context.Background()
	if _, err := s.serverFor(ScopeGit).Connect(ctx, st, nil); err != nil {
		t.Fatal(err)
	}
	cs, err := mcp.NewClient(&mcp.Implementation{Name: "git", Version: "0"}, nil).Connect(ctx, ct, nil)
	if err != nil {
		t.Fatal(err)
	}
	list, err := cs.ListTools(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	est := func(n int) int { return int(math.Ceil(float64(n) / 3)) }
	total := est(len([]rune(cs.InitializeResult().Instructions)))
	for _, tool := range list.Tools {
		schema, err := json.Marshal(tool.InputSchema)
		if err != nil {
			t.Fatal(err)
		}
		total += est(len([]rune(tool.Description))) + est(len(schema)) + est(len(tool.Name))
	}
	if len(list.Tools) != 1 || total > gitScopeTokenBudget {
		t.Errorf("git scope lists %d tools, %d tokens, budget %d", len(list.Tools), total, gitScopeTokenBudget)
	}
	t.Logf("git scope: %d tokens", total)
	raw, err := json.Marshal(list.Tools[0].InputSchema)
	if err != nil {
		t.Fatal(err)
	}
	var schema struct {
		Required   []string       `json:"required"`
		Properties map[string]any `json:"properties"`
	}
	if err := json.Unmarshal(raw, &schema); err != nil {
		t.Fatal(err)
	}
	if _, has := schema.Properties["effect"]; has || !slices.Equal(schema.Required, []string{"command", "intent"}) {
		t.Errorf("git exec schema requires %v and lists effect=%v, want command and intent only", schema.Required, has)
	}
}
