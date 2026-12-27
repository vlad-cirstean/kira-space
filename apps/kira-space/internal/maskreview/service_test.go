package maskreview

import (
	"context"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
)

// alteredTree reads the columns, then runs during before answering: a statement committed while a
// check was walking.
type alteredTree struct {
	columns []string
	during  func()
}

func (a *alteredTree) Children(_ context.Context, _, path string, _ bool) (tree.ChildrenResult, error) {
	if path != "" {
		return tree.ChildrenResult{}, nil
	}
	p := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})
	return tree.ChildrenResult{Nodes: []model.TreeNode{{Kind: "database", Name: "app", Path: p}}}, nil
}

func (a *alteredTree) SchemaColumns(context.Context, string, string, bool) (tree.SchemaColumnsResult, error) {
	var cols []model.ColumnMeta
	for _, c := range a.columns {
		cols = append(cols, model.ColumnMeta{Name: c})
	}
	if f := a.during; f != nil {
		a.during = nil
		f()
	}
	return tree.SchemaColumnsResult{Relations: []model.RelationColumns{{Name: "t", Kind: "table", Columns: cols}}}, nil
}

type noRows struct{}

func (noRows) List(string) ([]model.MaskRule, error)      { return nil, nil }
func (noRows) ListForConnection(string) ([]string, error) { return nil, nil }

func TestMarkStaleDuringCheck(t *testing.T) {
	summary := model.ConnectionSummary{ID: "c1"}
	summary.Kind, summary.MaskReviewOn = "mysql", true
	live := &alteredTree{columns: []string{"id"}}
	s := New(Deps{Tree: live, Rules: noRows{}, Reviewed: noRows{}})
	live.during = func() {
		live.columns = []string{"id", "ssn"}
		s.MarkStale(summary.ID)
	}

	s.For(context.Background(), summary)
	if w := s.For(context.Background(), summary); !w.Names["ssn"] {
		t.Fatalf("withheld = %v after a check that started before MarkStale", w.Names)
	}
}
