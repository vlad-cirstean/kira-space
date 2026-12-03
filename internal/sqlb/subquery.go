package sqlb

// Sub embeds q as a parenthesised subquery in a hand-written fragment of b (a builder's Var).
// go-sqlbuilder renders a builder passed to Var or Equal without parentheses, invalid SQL in a
// comparison or function call.
func Sub(b interface{ Var(arg any) string }, q Builder) string {
	return "(" + b.Var(q) + ")"
}
