package testsupport

import (
	"context"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ReadNoImplicitOrder asserts a read of a keyed object adds no order of its own when asked not to.
// path must be one a default read orders by its key.
func ReadNoImplicitOrder(path model.NodePath) Scenario {
	return Scenario{
		Name: "read: no implicit order",
		Run: func(t *testing.T, a adapters.Adapter, cfg model.ResolvedConnectionConfig) {
			t.Helper()
			for _, off := range []bool{true, false} {
				op := adapters.NewOpCtx("scenario-no-implicit-order")
				p, err := a.Read(context.Background(), adapters.ReadRequest{
					Path: path, PageSize: 1, Cursor: firstPageCursor(), NoImplicitOrder: off,
				}, op)
				if err != nil {
					t.Fatalf("Read (NoImplicitOrder %v): %v", off, err)
				}
				switch got := p.(type) {
				case page.TabularPage:
					if ordered := strings.Contains(op.Command(), "ORDER BY"); ordered == off {
						t.Errorf("NoImplicitOrder %v: command = %s", off, op.Command())
					}
					if off && got.Position.NextToken != nil {
						t.Error("an unordered read handed out a page token")
					}
				case page.DocumentPage:
					if (got.Position.Strategy == "keyset") == off || (got.Position.NextToken == nil) != off {
						t.Errorf("NoImplicitOrder %v: position = %+v", off, got.Position)
					}
				default:
					t.Fatalf("page kind = %T", p)
				}
			}
		},
	}
}

// DescribeNested asserts Describe flags exactly the columns in want as holding values inside
// themselves.
func DescribeNested(path model.NodePath, setup, teardown []string, database model.NodePath, want []string) Scenario {
	return Scenario{
		Name:     "describe: nested columns are flagged",
		Requires: func(caps adapters.Caps) bool { return caps.SQL },
		Run: func(t *testing.T, a adapters.Adapter, cfg model.ResolvedConnectionConfig) {
			t.Helper()
			execAll(t, a, database, setup)
			t.Cleanup(func() { execAll(t, a, database, teardown) })
			meta, err := a.Describe(context.Background(), path, adapters.NewOpCtx("scenario-describe-nested"))
			if err != nil {
				t.Fatalf("Describe: %v", err)
			}
			var got []string
			for _, c := range meta.Columns {
				if c.Nested {
					got = append(got, c.Name)
				}
			}
			if !slices.Equal(got, want) {
				t.Errorf("nested = %v, want %v", got, want)
			}
		},
	}
}
