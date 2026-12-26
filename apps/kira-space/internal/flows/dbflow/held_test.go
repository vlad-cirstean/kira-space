package dbflow

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/prompts"
)

const heldFile = `name: Sessions
kind: redis
host: localhost
port: 6379
mcp:
  enabled: true
masks:
  - column: email
    kind: email
`

// A file with mask rules on a kind without masking, as sync or a hand edit delivers it, keeps MCP
// off until the user decides.
func TestConnectionHeldWithoutMasking(t *testing.T) {
	app := flowharness.New(t)
	dir := app.W.ConnectionFiles.Dir()
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	for _, stem := range []string{"keep", "remove"} {
		if err := os.WriteFile(filepath.Join(dir, stem+".yaml"), []byte(heldFile), 0o600); err != nil {
			t.Fatal(err)
		}
	}
	app.W.ConnectionFiles.Reload()

	byFile := func(file string) model.ConnectionSummary {
		t.Helper()
		list, err := app.W.Connections.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, c := range list {
			if c.File == file {
				return c
			}
		}
		t.Fatalf("no connection for %s", file)
		return model.ConnectionSummary{}
	}
	noticed := func(id string) bool {
		for _, p := range app.W.Prompts.List() {
			if p.Kind == prompts.KindMcpHeld && p.Ref == id {
				return true
			}
		}
		return false
	}
	closed := func(c model.ConnectionSummary) {
		t.Helper()
		if c.McpEnabled || c.McpHeld || noticed(c.ID) {
			t.Fatalf("enabled=%v held=%v noticed=%v, want all off", c.McpEnabled, c.McpHeld, noticed(c.ID))
		}
	}

	keep, remove := byFile("keep.yaml"), byFile("remove.yaml")
	for _, c := range []model.ConnectionSummary{keep, remove} {
		if c.McpEnabled || !c.McpHeld || !noticed(c.ID) {
			t.Fatalf("%s: enabled=%v held=%v noticed=%v", c.File, c.McpEnabled, c.McpHeld, noticed(c.ID))
		}
	}

	// The UI half: tests/ui/studio/connection-mcp-held.spec.ts.
	const scenario = "connection-mcp-held"
	list, err := app.W.Connections.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, scenario, "ConnectionsService.List", list, flowharness.Mask("createdAt", "updatedAt"))
	var notices []prompts.Routed
	for _, p := range app.W.Prompts.List() {
		if p.Kind == prompts.KindMcpHeld {
			notices = append(notices, p)
		}
	}
	slices.SortFunc(notices, func(a, b prompts.Routed) int { return strings.Compare(a.Ref, b.Ref) })
	app.Contract(t, scenario, "PromptsService.List", notices, flowharness.Mask("createdAt"))

	args := bridge.ConnectionsIDArgs{ID: keep.ID}
	app.Contract(t, scenario, "args:ConnectionsService.DismissMcpNotice", args)
	if err := app.W.Connections.DismissMcpNotice(args); err != nil {
		t.Fatal(err)
	}
	closed(byFile("keep.yaml"))

	// Removing the last rule must not open the connection.
	rules, err := app.W.MaskRules.List(bridge.MaskRulesListArgs{ConnectionID: remove.ID})
	if err != nil || len(rules) != 1 {
		t.Fatalf("rules = %v, %v", rules, err)
	}
	if _, err := app.W.MaskRules.Upsert(bridge.MaskRulesUpsertArgs{
		ConnectionID: remove.ID, Fields: model.MaskRuleFields{ColumnName: "phone", Kind: model.MaskKindRedact},
	}); err == nil {
		t.Fatal("a new mask rule was accepted on a redis connection")
	}
	if err := app.W.MaskRules.Delete(bridge.MaskRulesDeleteArgs{ID: rules[0].ID}); err != nil {
		t.Fatal(err)
	}
	closed(byFile("remove.yaml"))
}
