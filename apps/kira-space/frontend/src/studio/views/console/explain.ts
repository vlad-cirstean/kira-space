// Strips leading comments as clickhouse/console.go `leadingCommentRE`, then requires leading SELECT
// or WITH; Explain targets only that shape.
const LEADING_COMMENT_RE = /^\s*(?:--[^\n]*\n|\/\*[\s\S]*?\*\/\s*)*/;
const EXPLAINABLE_RE = /^(SELECT|WITH)\b/i;
const TRAILING_SEMICOLON_RE = /;\s*$/;

// Synchronous gate for the Explain button and auto-explain filter; Go re-checks with
// queryplan.Explainable.
export function isExplainable(sql: string): boolean {
  const stripped = sql.replace(LEADING_COMMENT_RE, '').trimStart();
  if (!EXPLAINABLE_RE.test(stripped)) return false;
  // A leading SELECT/WITH says nothing about a second statement: Postgres runs every command in one
  // Query. Check the raw text minus one trailing `;`.
  const raw = sql.replace(TRAILING_SEMICOLON_RE, '');
  return !raw.includes(';');
}
