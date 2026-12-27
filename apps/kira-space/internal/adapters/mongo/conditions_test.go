package mongo

import (
	"encoding/json"
	"testing"

	"go.mongodb.org/mongo-driver/v2/bson"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func TestConditionClause(t *testing.T) {
	const oid = "0123456789abcdef01234567"
	cases := []struct {
		name string
		cond model.Condition
		want string
	}{
		{"a string may be an id", model.Condition{Column: "a", Op: model.CondEq, Values: []any{oid}},
			`{"a":{"$in":["` + oid + `",{"$oid":"` + oid + `"}]}}`},
		{"or a date", model.Condition{Column: "a", Op: model.CondEq, Values: []any{"1970-01-01T00:00:01Z"}},
			`{"a":{"$in":["1970-01-01T00:00:01Z",{"$date":{"$numberLong":"1000"}}]}}`},
		{"an operator-shaped value stays data", model.Condition{Column: "a", Op: model.CondEq, Values: []any{`{"$ne":null}`}},
			`{"a":{"$in":["{\"$ne\":null}"]}}`},
		{"ne keeps missing fields out", model.Condition{Column: "a", Op: model.CondNe, Values: []any{json.Number("2")}},
			`{"a":{"$nin":[{"$numberLong":"2"},null]}}`},
		{"a fraction bounds each number type apart", model.Condition{Column: "a", Op: model.CondGt, Values: []any{json.Number("0.1")}},
			`{"$or":[{"a":{"$gt":{"$numberDouble":"0.1"},"$type":["double","int","long"]}},{"a":{"$gt":{"$numberDecimal":"0.1"},"$type":["decimal"]}}]}`},
		{"an integer range needs one bound", model.Condition{Column: "a.b", Op: model.CondLte, Values: []any{json.Number("3")}},
			`{"a.b":{"$lte":{"$numberLong":"3"}}}`},
		{"like escapes regex text", model.Condition{Column: "a", Op: model.CondLike, Values: []any{"%a.b_(\n"}},
			`{"a":{"$regularExpression":{"pattern":"^.*a\\.b.\\(\n\\z","options":"s"}}}`},
		{"isNull", model.Condition{Column: "a", Op: model.CondIsNull}, `{"a":null}`},
		{"notNull", model.Condition{Column: "a", Op: model.CondNotNull}, `{"a":{"$ne":null}}`},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			clause, err := conditionClause(tc.cond)
			if err != nil {
				t.Fatal(err)
			}
			got, err := bson.MarshalExtJSON(clause, true, false)
			if err != nil {
				t.Fatal(err)
			}
			if string(got) != tc.want {
				t.Errorf("got  %s\nwant %s", got, tc.want)
			}
		})
	}

	for _, field := range []string{"$where", "a.$b", "a..b", "", "a\x00"} {
		if _, err := conditionClause(model.Condition{Column: field, Op: model.CondIsNull}); err == nil {
			t.Errorf("field %q accepted", field)
		}
	}
}
