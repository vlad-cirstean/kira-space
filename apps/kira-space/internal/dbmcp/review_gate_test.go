package dbmcp

import (
	"context"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
)

// lateSchemaTree lists schema s2 only on a refreshed listing: it was created after the connect.
type lateSchemaTree struct{}

func (lateSchemaTree) Children(_ context.Context, _, path string, refresh bool) (tree.ChildrenResult, error) {
	db := model.PathSegment{Kind: "database", Name: "app"}
	node := func(segs ...model.PathSegment) model.TreeNode {
		last := segs[len(segs)-1]
		return model.TreeNode{Kind: last.Kind, Name: last.Name, Path: model.EncodePath(segs)}
	}
	if path == "" {
		return tree.ChildrenResult{Nodes: []model.TreeNode{node(db)}}, nil
	}
	nodes := []model.TreeNode{node(db, model.PathSegment{Kind: "schema", Name: "s1"})}
	if refresh {
		nodes = append(nodes, node(db, model.PathSegment{Kind: "schema", Name: "s2"}))
	}
	return tree.ChildrenResult{Nodes: nodes}, nil
}

func (lateSchemaTree) SchemaColumns(_ context.Context, _, path string, _ bool) (tree.SchemaColumnsResult, error) {
	cols := []model.ColumnMeta{{Name: "x"}}
	if strings.HasSuffix(path, "schema:s2") {
		cols = []model.ColumnMeta{{Name: "id"}, {Name: "ssn"}}
	}
	return tree.SchemaColumnsResult{Relations: []model.RelationColumns{{Name: "t", Kind: "table", Columns: cols}}}, nil
}

type noRules struct{}

func (noRules) List(string) ([]model.MaskRule, error)      { return nil, nil }
func (noRules) ListForConnection(string) ([]string, error) { return nil, nil }

func TestCoverColumnsUnseenColumns(t *testing.T) {
	summary := model.ConnectionSummary{ID: "c1"}
	summary.Kind, summary.MaskReviewOn = "postgres", true
	s := &Server{cfg: Config{
		MaskRules:    fakeMaskRulesNone{},
		ColumnReview: maskreview.New(maskreview.Deps{Tree: lateSchemaTree{}, Rules: noRules{}, Reviewed: noRules{}}),
	}}
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}, {Kind: "schema", Name: "s2"}, {Kind: "table", Name: "t"}})
	cover := func(columns ...string) (maskset, bool) {
		t.Helper()
		set, refusal, err := s.maskStateFor(context.Background(), summary)
		if refusal != nil || err != nil {
			t.Fatalf("maskStateFor = %v, %v", refusal, err)
		}
		var meta model.ObjectMeta
		for _, c := range columns {
			meta.Columns = append(meta.Columns, model.ColumnMeta{Name: c})
		}
		set, refusal, err = s.coverColumns(context.Background(), summary, meta, path, set)
		if err != nil {
			t.Fatal(err)
		}
		return set, refusal != nil
	}

	set, refused := cover("id", "ssn")
	if !refused && !(set.withheld["id"] && set.withheld["ssn"]) {
		t.Fatalf("a table in a new schema passed with withheld = %v", set.withheld)
	}
	// A column no check lists cannot be reviewed at all.
	if set, refused = cover("id", "ssn", "ghost"); !refused && !slices.Contains(withheldNames(set), "ghost") {
		t.Fatalf("an unlisted column passed with withheld = %v", set.withheld)
	}
}

func withheldNames(set maskset) []string {
	var out []string
	for n := range set.withheld {
		out = append(out, n)
	}
	return out
}
