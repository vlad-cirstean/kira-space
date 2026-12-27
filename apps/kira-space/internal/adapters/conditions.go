package adapters

import (
	"encoding/json"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ConditionOperators maps each structured-condition operator to its SQL spelling.
var ConditionOperators = map[string]string{
	model.CondEq: "=", model.CondNe: "<>", model.CondLt: "<", model.CondLte: "<=",
	model.CondGt: ">", model.CondGte: ">=", model.CondLike: "LIKE",
}

// CheckCondition refuses a condition with an unknown operator, a wrong value count or a value that
// is no scalar.
func CheckCondition(c model.Condition) error {
	switch c.Op {
	case model.CondIsNull, model.CondNotNull:
		return nil
	case model.CondIn:
		if len(c.Values) == 0 {
			return Contract("in condition on "+c.Column+" has no values", nil)
		}
	default:
		if _, ok := ConditionOperators[c.Op]; !ok {
			return Contract("unknown condition operator: "+c.Op, nil)
		}
		if len(c.Values) != 1 {
			return Contract(c.Op+" condition on "+c.Column+" needs one value", nil)
		}
	}
	for _, v := range c.Values {
		switch v.(type) {
		case bool, json.Number, string:
		default:
			return Contract("condition value on "+c.Column+" must be a string, number or boolean", nil)
		}
	}
	return nil
}

// BuildConditionsSQL renders `(c1) AND (c2) ...` with bound values; placeholder gets the column so
// ClickHouse can type it.
func BuildConditionsSQL(conds []model.Condition, columns map[string]model.ColumnMeta, quote func(string) string,
	placeholder func(idx int, col model.ColumnMeta) string, addParam func(any) int, isBinary func(string) bool) (string, error) {
	parts := make([]string, 0, len(conds))
	for _, c := range conds {
		col, ok := columns[c.Column]
		if !ok {
			return "", New(CodeNotFound, "unknown column in condition: "+c.Column, nil)
		}
		if err := CheckCondition(c); err != nil {
			return "", err
		}
		name := quote(c.Column)
		var phs []string
		if c.Op != model.CondIsNull && c.Op != model.CondNotNull {
			for _, v := range c.Values {
				bound, err := conditionValue(v, c.Column, isBinary(c.Column))
				if err != nil {
					return "", err
				}
				phs = append(phs, placeholder(addParam(bound), col))
			}
		}
		switch c.Op {
		case model.CondIsNull:
			parts = append(parts, "("+name+" IS NULL)")
		case model.CondNotNull:
			parts = append(parts, "("+name+" IS NOT NULL)")
		case model.CondIn:
			parts = append(parts, "("+name+" IN ("+strings.Join(phs, ", ")+"))")
		default:
			parts = append(parts, "("+name+" "+ConditionOperators[c.Op]+" "+phs[0]+")")
		}
	}
	return strings.Join(parts, " AND "), nil
}

// conditionValue binds a value CheckCondition accepted.
func conditionValue(v any, column string, binary bool) (any, error) {
	var text string
	switch x := v.(type) {
	case bool:
		if binary {
			return nil, Contract("a boolean cannot filter binary column "+column, nil)
		}
		return x, nil
	case json.Number:
		text = x.String()
	case string:
		text = x
	}
	if !binary {
		return text, nil
	}
	decoded, err := DecodeBinaryCellText(text)
	if err != nil {
		return nil, New(CodeQuery, "condition value on binary column "+column+": "+err.Error(), nil)
	}
	return decoded, nil
}

// AppendWhere ANDs extra (a parenthesised predicate list) onto a WHERE clause, or starts one.
func AppendWhere(whereSQL, extra string) string {
	switch {
	case extra == "":
		return whereSQL
	case whereSQL == "":
		return "WHERE " + extra
	default:
		return whereSQL + " AND " + extra
	}
}

// ApplyConditions ANDs structured conditions onto whereSQL; binary detection covers every catalog
// column, as a condition may filter an omitted one.
func ApplyConditions(whereSQL string, conds []model.Condition, columns []model.ColumnMeta, quote func(string) string,
	placeholder func(int) string, addParam func(any) int, typeClassFor func(string) page.TypeClass) (string, error) {
	if len(conds) == 0 {
		return whereSQL, nil
	}
	byName := make(map[string]model.ColumnMeta, len(columns))
	for _, c := range columns {
		byName[c.Name] = c
	}
	extra, err := BuildConditionsSQL(conds, byName, quote, func(idx int, _ model.ColumnMeta) string { return placeholder(idx) },
		addParam, BinaryColumnsOf(columns, typeClassFor))
	if err != nil {
		return "", err
	}
	return AppendWhere(whereSQL, extra), nil
}

// RejectConditions refuses structured conditions on engines without them; dbmcp never sends them
// there.
func RejectConditions(kind string, conds []model.Condition) error {
	if len(conds) > 0 {
		return Unsupported(kind, "structured conditions")
	}
	return nil
}

// CheckFieldPath refuses a dotted document field path a server would read as an operator or cut
// short.
func CheckFieldPath(path string) error {
	if strings.ContainsRune(path, 0) {
		return Contract("a field path holds no NUL", nil)
	}
	for segment := range strings.SplitSeq(path, ".") {
		if segment == "" || strings.HasPrefix(segment, "$") {
			return Contract("not a field path: "+path, nil)
		}
	}
	return nil
}
