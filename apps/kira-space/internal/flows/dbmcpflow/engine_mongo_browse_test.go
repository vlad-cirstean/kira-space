package dbmcpflow

import (
	"context"
	"encoding/json"
	"strings"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"
	"go.mongodb.org/mongo-driver/v2/bson"
	mongodriver "go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/options"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

const mongoBrowseColl, mongoBrowseView = "p972_people", "p972_people_view"

func mongoPath(collection string) string {
	return flowtest.NodePath("database", testsupport.MongoDatabase, "collection", collection)
}

func seedMongoPeople(t *testing.T) {
	t.Helper()
	client, err := mongodriver.Connect(options.Client().ApplyURI(testsupport.StartMongo(t).RootURI))
	if err != nil {
		t.Fatal(err)
	}
	db := client.Database(testsupport.MongoDatabase)
	drop := func() {
		_ = db.Collection(mongoBrowseView).Drop(context.Background())
		_ = db.Collection(mongoBrowseColl).Drop(context.Background())
	}
	drop()
	t.Cleanup(func() {
		drop()
		_ = client.Disconnect(context.Background())
	})
	person := func(id, name, email string, extra ...bson.E) bson.D {
		return append(bson.D{
			{Key: "_id", Value: id},
			{Key: "name", Value: name},
			{Key: "profile", Value: bson.D{{Key: "email", Value: email}, {Key: "city", Value: "Oslo"}}},
			{Key: "phones", Value: bson.A{"555-0101", "555-0102"}},
		}, extra...)
	}
	if _, err := db.Collection(mongoBrowseColl).InsertMany(ctx, []any{
		person("u1", "Ada", "ada@x.io"),
		person("u2", "Cy", "cy@x.io"),
		person("u3", "Di", "di@x.io", bson.E{Key: "blob", Value: strings.Repeat("x", 70<<10)}),
	}); err != nil {
		t.Fatal(err)
	}
	if err := db.CreateView(ctx, mongoBrowseView, mongoBrowseColl, mongodriver.Pipeline{}); err != nil {
		t.Fatal(err)
	}
}

type mongoBrowseOut struct {
	Documents []struct {
		ID   string `json:"id"`
		Body string `json:"body"`
	} `json:"documents"`
	WithheldDocuments int  `json:"withheldDocuments"`
	HasMore           bool `json:"hasMore"`
	NextOffset        *int `json:"nextOffset"`
	StableOrder       bool `json:"stableOrder"`
}

func TestDbMcpMongoBrowse(t *testing.T) {
	engineTest(t, []string{"mongodb"}, func(t *testing.T, e engine, f *fixture, sess *mcp.ClientSession) {
		rig.RequireDocker(t)
		seedMongoPeople(t)
		f.engineConn(t, e, func(c *model.ConnectionFields) {
			c.McpTables = []string{testsupport.MongoDatabase + "." + mongoBrowseColl, testsupport.MongoDatabase + "." + mongoBrowseView}
		})
		on := func(collection string, args map[string]any) *mcp.CallToolResult {
			t.Helper()
			return browse(t, sess, f.connID, mergeArgs(map[string]any{"path": mongoPath(collection)}, args))
		}
		rows := func(args map[string]any) mongoBrowseOut {
			t.Helper()
			r := on(mongoBrowseColl, args)
			var out mongoBrowseOut
			if r.IsError || json.Unmarshal([]byte(text(r)), &out) != nil {
				t.Fatalf("browse_table %v = %q", args, text(r))
			}
			return out
		}
		ids := func(out mongoBrowseOut) string {
			var list []string
			for _, d := range out.Documents {
				list = append(list, d.ID)
			}
			return strings.Join(list, " ")
		}
		filter := func(column, op string, value any) map[string]any {
			f := map[string]any{"column": column, "op": op}
			if value != nil {
				f["value"] = value
			}
			return map[string]any{"filters": []any{f}}
		}

		// Unmasked: filters, default _id order, offset paging, count, view.
		page := rows(map[string]any{"limit": 2})
		if ids(page) != `"u1" "u2"` || !page.HasMore || page.NextOffset == nil || *page.NextOffset != 2 || !page.StableOrder {
			t.Fatalf("first page = %+v", page)
		}
		if got := ids(rows(map[string]any{"limit": 2, "offset": 2})); got != `"u3"` {
			t.Fatalf("second page ids = %s", got)
		}
		if got := ids(rows(filter("profile.email", "like", "cy@%"))); got != `"u2"` {
			t.Fatalf("like filter ids = %s", got)
		}
		if r := on(mongoBrowseColl, mergeArgs(filter("name", "ne", "Ada"), map[string]any{"count": true})); !strings.Contains(text(r), `"count":2`) {
			t.Fatalf("count = %q", text(r))
		}
		if r := on(mongoBrowseView, nil); r.IsError {
			t.Fatalf("unmasked view browse = %q", text(r))
		}
		wantRefusal(t, on("p972_other", nil), "not listed")
		wantRefusal(t, on(mongoBrowseColl, map[string]any{"columns": []any{"profile", "profile.city"}}), "overlap")
		wantRefusal(t, on(mongoBrowseColl, filter("$where", "eq", "1")), "not a dotted field path")

		mask := func(field string) {
			t.Helper()
			if _, err := f.app.W.MaskRules.Upsert(bridge.MaskRulesUpsertArgs{ConnectionID: f.connID, Fields: model.MaskRuleFields{TableName: "*", ColumnName: field, Kind: "redact"}}); err != nil {
				t.Fatal(err)
			}
		}
		mask("profile.email")
		mask("phones")
		masked := rows(nil)
		if len(masked.Documents) != 2 || masked.WithheldDocuments != 1 {
			t.Fatalf("masked page = %+v, want the cut document withheld", masked)
		}
		for _, d := range masked.Documents {
			for _, leak := range []string{"@x.io", "555-01"} {
				if strings.Contains(d.Body, leak) {
					t.Fatalf("masked body leaks %q: %s", leak, d.Body)
				}
			}
			if !strings.Contains(d.Body, "Oslo") {
				t.Fatalf("masked body lost an unmasked field: %s", d.Body)
			}
		}
		if got := rows(map[string]any{"columns": []any{"name"}}); len(got.Documents) != 3 {
			t.Fatalf("projected page = %+v, want every document small enough to mask", got)
		}
		wantRefusal(t, on(mongoBrowseColl, filter("profile.email", "eq", "ada@x.io")), "masked")
		wantRefusal(t, on(mongoBrowseColl, filter("phones.0", "eq", "555-0101")), "masked")
		if got := ids(rows(filter("profile.email", "notNull", nil))); got == "" {
			t.Fatal("a null test on a masked field returned nothing")
		}
		wantRefusal(t, on(mongoBrowseColl, map[string]any{"order": []any{map[string]any{"column": "name", "direction": "asc"}}}), "_id only")
		wantRefusal(t, on(mongoBrowseView, nil), "view")

		mask("_id")
		for _, d := range rows(map[string]any{"columns": []any{"name"}}).Documents {
			if strings.Contains(d.ID, "u") || strings.Contains(d.Body, `"u`) {
				t.Fatalf("masked _id leaks: %s %s", d.ID, d.Body)
			}
		}
		wantRefusal(t, on(mongoBrowseColl, map[string]any{"order": []any{map[string]any{"column": "_id", "direction": "asc"}}}), "_id")

		// A custom query is neither masked nor limited to the list.
		if r := e.run(t, sess, f.connID, "db."+mongoBrowseColl+".find({})", "read"); r.IsError || !strings.Contains(text(r), "ada@x.io") {
			t.Fatalf("run_query = %q, want unmasked documents", text(r))
		}
	})
}
