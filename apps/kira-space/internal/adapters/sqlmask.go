package adapters

// StatementRedactor is optional adapter surface returning an audit-safe statement (no literal
// data); ok is false when redaction is uncertain.
type StatementRedactor interface {
	RedactStatement(statement string) (redacted string, ok bool)
}

const maskedLiteral = "'…'"

// MaskSQLLiterals replaces string literals with '...' and drops comments; ok is false when a
// literal's extent is uncertain.
func MaskSQLLiterals(statement string, d SQLDialect) (masked string, ok bool) {
	stripped, hazard := lexSQLComments(statement, d)
	if hazard != "" {
		return "", false
	}
	r := []rune(stripped)
	out := make([]rune, 0, len(r))
	for i := 0; i < len(r); {
		c := r[i]
		isString := c == '\'' || (c == '"' && d.HashComments)
		if !isString && (c == '"' || c == '`') {
			end := scanQuote(r, i, false)
			if end-i < 2 || r[end-1] != c {
				return "", false
			}
			out = append(out, r[i:end]...)
			i = end
			continue
		}
		if !isString {
			out = append(out, c)
			i++
			continue
		}
		end := scanQuote(r, i, false)
		if end-i < 2 || r[end-1] != c {
			return "", false
		}
		out = append(out, []rune(maskedLiteral)...)
		i = end
	}
	return string(out), true
}
