package mongo

import (
	"encoding/json"
	"regexp"
	"strconv"
	"strings"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Structured conditions become a filter document: a field is a key and a value is bound as BSON, so
// neither is ever read as an operator.

var rangeOperators = map[string]string{
	model.CondLt: "$lt", model.CondLte: "$lte", model.CondGt: "$gt", model.CondGte: "$gte",
}

// withConditions ANDs conds onto filter.
func withConditions(filter bson.D, conds []model.Condition) (bson.D, error) {
	if len(conds) == 0 {
		return filter, nil
	}
	clauses := bson.A{}
	if len(filter) > 0 {
		clauses = append(clauses, filter)
	}
	for _, c := range conds {
		clause, err := conditionClause(c)
		if err != nil {
			return nil, err
		}
		clauses = append(clauses, clause)
	}
	return bson.D{{Key: "$and", Value: clauses}}, nil
}

// checkFieldPath refuses a dotted path the server would read as an operator or cut short.
func checkFieldPath(path string) error {
	if strings.ContainsRune(path, 0) {
		return adapters.Contract("a field path holds no NUL", nil)
	}
	for segment := range strings.SplitSeq(path, ".") {
		if segment == "" || strings.HasPrefix(segment, "$") {
			return adapters.Contract("not a field path: "+path, nil)
		}
	}
	return nil
}

func conditionClause(c model.Condition) (bson.D, error) {
	if err := checkFieldPath(c.Column); err != nil {
		return nil, err
	}
	if err := adapters.CheckCondition(c); err != nil {
		return nil, err
	}
	field := func(value any) bson.D { return bson.D{{Key: c.Column, Value: value}} }
	switch c.Op {
	// A missing field counts as null.
	case model.CondIsNull:
		return field(nil), nil
	case model.CondNotNull:
		return field(bson.D{{Key: "$ne", Value: nil}}), nil
	case model.CondLike:
		pattern, err := likePattern(c.Column, c.Values[0])
		if err != nil {
			return nil, err
		}
		return field(bson.Regex{Pattern: pattern, Options: "s"}), nil
	}
	bound := bson.A{}
	for _, v := range c.Values {
		values, err := bindings(c.Column, v)
		if err != nil {
			return nil, err
		}
		bound = append(bound, values...)
	}
	switch c.Op {
	case model.CondEq, model.CondIn:
		return field(bson.D{{Key: "$in", Value: bound}}), nil
	case model.CondNe:
		// null in the list keeps missing and null fields out, as `<>` does in SQL.
		return field(bson.D{{Key: "$nin", Value: append(bound, nil)}}), nil
	}
	return rangeClause(c.Column, rangeOperators[c.Op], bound), nil
}

// bindings lists every BSON value v can mean.
func bindings(column string, v any) (bson.A, error) {
	switch x := v.(type) {
	case string:
		out := bson.A{x}
		if id, err := bson.ObjectIDFromHex(x); err == nil {
			out = append(out, id)
		}
		if t, err := time.Parse(time.RFC3339Nano, x); err == nil {
			out = append(out, bson.NewDateTimeFromTime(t))
		}
		return out, nil
	case json.Number:
		if i, err := x.Int64(); err == nil {
			return bson.A{i}, nil
		}
		out := bson.A{}
		if f, err := strconv.ParseFloat(x.String(), 64); err == nil {
			out = append(out, f)
		}
		if d, err := bson.ParseDecimal128(x.String()); err == nil {
			out = append(out, d)
		}
		if len(out) == 0 {
			return nil, adapters.Contract("condition value on "+column+" is not a number MongoDB can hold", nil)
		}
		return out, nil
	}
	return bson.A{v}, nil
}

// rangeClause compares with each type's own value; MongoDB ranges only match the bound's type.
func rangeClause(column, op string, bound bson.A) bson.D {
	_, hasDouble := bound[0].(float64)
	branches := make(bson.A, len(bound))
	for i, value := range bound {
		test := bson.D{{Key: op, Value: value}}
		// A double and a decimal of one text differ slightly, so each bounds only its own numbers.
		if hasDouble && len(bound) > 1 {
			types := bson.A{"double", "int", "long"}
			if _, ok := value.(bson.Decimal128); ok {
				types = bson.A{"decimal"}
			}
			test = append(test, bson.E{Key: "$type", Value: types})
		}
		branches[i] = bson.D{{Key: column, Value: test}}
	}
	if len(branches) == 1 {
		return branches[0].(bson.D)
	}
	return bson.D{{Key: "$or", Value: branches}}
}

// likePattern is an anchored, case-sensitive regex: % is any run, _ any one character, the rest
// literal.
func likePattern(column string, v any) (string, error) {
	var text string
	switch x := v.(type) {
	case string:
		text = x
	case json.Number:
		text = x.String()
	default:
		return "", adapters.Contract("like on "+column+" needs a text value", nil)
	}
	if strings.ContainsRune(text, 0) {
		return "", adapters.Contract("a like pattern holds no NUL", nil)
	}
	var b strings.Builder
	b.WriteByte('^')
	for _, r := range text {
		switch r {
		case '%':
			b.WriteString(".*")
		case '_':
			b.WriteByte('.')
		default:
			b.WriteString(regexp.QuoteMeta(string(r)))
		}
	}
	// \z, not $: $ also matches before a final newline.
	b.WriteString(`\z`)
	return b.String(), nil
}
