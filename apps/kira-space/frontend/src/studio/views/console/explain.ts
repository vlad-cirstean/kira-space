// Strips leading comments the same way clickhouse/console.go's own
// leadingCommentRE does, then requires a leading SELECT/WITH. Explain targets the statement at
// the cursor (statementAtCursor, same call *Run statement* makes) and only that shape — DML is
// genuinely safe to EXPLAIN without ANALYZE on four of the five dialects, but one
// explainability rule is simpler than two, and auto-explain's own SPEC wording is "every SELECT
// query".
const LEADING_COMMENT_RE = /^\s*(?:--[^\n]*\n|\/\*[\s\S]*?\*\/\s*)*/;
const EXPLAINABLE_RE = /^(SELECT|WITH)\b/i;
const TRAILING_SEMICOLON_RE = /;\s*$/;

// Synchronous gate for the Explain button and the auto-explain filter; Go re-checks with
// queryplan.Explainable.
export function isExplainable(sql: string): boolean {
  const stripped = sql.replace(LEADING_COMMENT_RE, '').trimStart();
  if (!EXPLAINABLE_RE.test(stripped)) return false;
  // A leading SELECT/WITH says nothing about a second statement smuggled behind it — the splitter
  // that decided this was "one statement" can itself be fooled (Postgres E'...' strings, `$` inside
  // an identifier), and Postgres's simple protocol runs every command in one Query message, so a
  // merged `SELECT ...; DELETE ...` would execute the DELETE too once wrapped in EXPLAIN. Checked
  // against the RAW text, after stripping at most one trailing `;` — never the lexer's own span
  // boundaries — mirroring adapters.ClassifySQL's own embedded-semicolon guard
  // (internal/adapters/classify.go), so no splitter bug can defeat it either way. A `;` genuinely
  // inside a string literal costs a disabled Explain button, never a write.
  const raw = sql.replace(TRAILING_SEMICOLON_RE, '');
  return !raw.includes(';');
}
