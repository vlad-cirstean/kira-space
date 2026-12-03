// Strips leading comments as clickhouse/console.go `leadingCommentRE`, then requires leading SELECT or WITH; Explain targets only that shape at the cursor.
const LEADING_COMMENT_RE = /^\s*(?:--[^\n]*\n|\/\*[\s\S]*?\*\/\s*)*/;
const EXPLAINABLE_RE = /^(SELECT|WITH)\b/i;
const TRAILING_SEMICOLON_RE = /;\s*$/;

// Synchronous gate for the Explain button and auto-explain filter; Go re-checks with queryplan.Explainable.
export function isExplainable(sql: string): boolean {
  const stripped = sql.replace(LEADING_COMMENT_RE, '').trimStart();
  if (!EXPLAINABLE_RE.test(stripped)) return false;
  // A leading SELECT/WITH says nothing about a second statement: the splitter can be fooled (Postgres E'...', `$` in identifiers) and Postgres's simple protocol runs every command in one Query.
  // A merged `SELECT ...; DELETE ...` would run the DELETE under EXPLAIN, so check the raw text after stripping one trailing `;` (as adapters.ClassifySQL).
  // A `;` inside a string costs a disabled button, never a write.
  const raw = sql.replace(TRAILING_SEMICOLON_RE, '');
  return !raw.includes(';');
}
