// Strips leading comments as clickhouse/console.go's `leadingCommentRE`, then requires leading SELECT/WITH. Explain
// targets the statement at the cursor and only that shape: one explainability rule, per "every SELECT query".
const LEADING_COMMENT_RE = /^\s*(?:--[^\n]*\n|\/\*[\s\S]*?\*\/\s*)*/;
const EXPLAINABLE_RE = /^(SELECT|WITH)\b/i;
const TRAILING_SEMICOLON_RE = /;\s*$/;

// Synchronous gate for the Explain button and the auto-explain filter; Go re-checks with
// queryplan.Explainable.
export function isExplainable(sql: string): boolean {
  const stripped = sql.replace(LEADING_COMMENT_RE, '').trimStart();
  if (!EXPLAINABLE_RE.test(stripped)) return false;
  // A leading SELECT/WITH says nothing about a second statement behind it: the splitter can be fooled (Postgres
  // E'...', `$` in identifiers) and Postgres's simple protocol runs every command in one Query, so a merged `SELECT
  // ...; DELETE ...` would run the DELETE under EXPLAIN. Check the RAW text after stripping one trailing `;`, as
  // adapters.ClassifySQL does. A `;` inside a string costs a disabled button, never a write.
  const raw = sql.replace(TRAILING_SEMICOLON_RE, '');
  return !raw.includes(';');
}
