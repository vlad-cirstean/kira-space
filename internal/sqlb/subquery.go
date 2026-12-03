package sqlb

// Sub embeds q as a parenthesised subquery in a hand-written fragment of b. go-sqlbuilder renders a
// builder passed to Var or Equal unparenthesised, invalid in comparisons.
func Sub(b interface{ Var(arg any) string }, q Builder) string {
	return "(" + b.Var(q) + ")"
}
