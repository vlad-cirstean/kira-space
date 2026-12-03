package dbmcp

import (
	"context"
	"encoding/json"
	"math"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"
)

type (
	budgetOps     struct{ OpsControl }
	budgetScripts struct{ ScriptControl }
	budgetKept    struct{ KeptStore }
	budgetJS      struct{ ScriptEngine }
	budgetOp      struct{ OpRunner }
)

const (
	// toolListTokenBudget caps what a client loads on connect: instructions plus every tool, as the
	// repo estimates tokens (ceil(runes/3)). Aim is efficient texts, not the number: lower it with the
	// texts; raise it only by what a new arg needs, after trimming duplicated text and with terse arg text (P742: 4000 to 4020; P769: exec, measured at 427 tokens, 4020 to 4447; P769 iter2: exec environmentId and select with jq patterns, +128, to 4575; keep, +72, to 4647; P774: exec description names no CLI, +6, to 4653; P774: docker +233, gh +202, to 5088; P775: git +301, to 5389; P773: api_request and kube_read removed, exec confirm, inputs, review added; measured 4097; P776: time caps and Stop note in exec, exec in operations, +54, to 4151; P792: exec grammar lists every flag, no hidden ones, plus one-word flag, no-shell and outsideSubset text, +924, to 5075; P798: exec text deduped, -56, to 5019).
	toolListTokenBudget = 5019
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
		Ops: budgetOps{}, Scripts: budgetScripts{}, Kept: budgetKept{}, JS: budgetJS{}, ScriptOps: budgetOp{},
		ScriptsOn: func() bool { return true },
		Exec:      &ExecConfig{Enabled: func() bool { return true }},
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
