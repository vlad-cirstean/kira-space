// quoteIdent lives here (shared with grid/filterCompletion.ts) so the backtick/double-quote split
// has one definition. Trust boundary as grid/menu.ts: generated as literal SQL text once, never
// validated against the column's type.
//
// A quoting-and-grammar family, not a product: MariaDB and MySQL share one dialect ('mysql',
// languages.ts maps MariaDB to lang-sql's `MySQL`). sqlDialectFor is the one place that decision is
// made: a kind missing from an inline check would fall to `undefined`, which quoteIdent reads as
// "double-quote it", emitting invalid double-quoted identifiers for MySQL into grid/menu.ts's
// generated *Filter by this value* and FK-navigation predicates.
import type { ConnectionKind } from '@shared/domain/connection';
import type { SqlLexOptions } from '@shared/domain/sqlLex';

// SQLite is its own member, not folded into 'mysql': it double-quotes identifiers (quoteIdent's
// default branch) but has its own lang-sql dialect (languages.ts), so mapping it to 'postgres'
// would mislead. ClickHouse is a fourth member: it backtick-quotes like mysql
// (BACKTICK_DIALECTS) with its own grammar and languages.ts dialect.
export type SqlDialect = 'postgres' | 'mysql' | 'sqlite' | 'clickhouse';

/** undefined for a kind with no SQL surface (mongodb, redis, kafka, sqs, s3) or no connection. */
export function sqlDialectFor(kind: ConnectionKind | undefined): SqlDialect | undefined {
  if (kind === 'postgres') return 'postgres';
  if (kind === 'mariadb' || kind === 'mysql') return 'mysql';
  if (kind === 'sqlite') return 'sqlite';
  if (kind === 'clickhouse') return 'clickhouse';
  return undefined;
}

// ClickHouse quotes identifiers with backticks too (its own create_table_query output
// confirms it, F28) — a set rather than a second `=== 'mysql'` check, so a future backtick dialect
// only ever needs one line added here.
const BACKTICK_DIALECTS = new Set<SqlDialect>(['mysql', 'clickhouse']);

export function quoteIdent(dialect: SqlDialect | undefined, name: string): string {
  if (dialect && BACKTICK_DIALECTS.has(dialect)) {
    // ClickHouse reads a backtick-quoted identifier with a string literal's backslash-escape rules
    // (clickhouse/read.go quoteIdent); MySQL does not. Doubling backticks alone would let a name
    // containing `\` escape its closing backtick. Escape `\` first, as Go does, then double
    // backticks. A NUL has no quoted spelling in either grammar (Go panics): stripped, since this
    // builds a SQL string for the user to see, not a request that can fail loudly.
    const safe =
      dialect === 'clickhouse' ? name.split('\u0000').join('').replace(/\\/g, '\\\\') : name;
    return `\`${safe.replace(/`/g, '``')}\``;
  }
  return `"${name.replace(/"/g, '""')}"`;
}

// A backslash in a standard SQL single-quoted literal is an ordinary character; only MySQL/MariaDB
// (and ClickHouse) treat it as an escape. sql-split.ts/sqlLint.ts's quote-scanning loop needs the
// regime, or a Postgres/SQLite literal ending in a backslash (`'foo\'`) has its closing quote read
// as escaped and the scan runs past the literal.
const BACKSLASH_ESCAPE_DIALECTS = new Set<SqlDialect>(['mysql', 'clickhouse']);

/** true when `dialect`'s string literals treat a backslash as an escape character — undefined
 *  (no SQL dialect, e.g. a Mongo/Redis console) keeps the default of `true` since
 *  nothing about that case was in scope for this fix.
 *  Module-private since lexOptionsFor below became the only caller. */
function backslashEscapesFor(dialect: SqlDialect | undefined): boolean {
  return dialect === undefined || BACKSLASH_ESCAPE_DIALECTS.has(dialect);
}

// Dollar-quote scanning ($$...$$, $tag$...$tag$) in sql-split.ts/sqlLint.ts is Postgres-only. Run
// for every dialect, a MySQL identifier with two `$` (legal) reads as an unclosed open tag and the
// scanner swallows the rest of the document into one statement ("Run all" runs one statement).
// `undefined` (dialect unknown) keeps the universal behaviour, like backslashEscapesFor's
// "unknown defaults to the more permissive reading".
function dollarQuotingFor(dialect: SqlDialect | undefined): boolean {
  return dialect === undefined || dialect === 'postgres';
}

// The four new sql-lex.ts options, one helper each, same shape as
// backslashEscapesFor/dollarQuotingFor above. Unlike those two, none of these four has a pre-fix
// universal behaviour to preserve — they are new lexical forms, previously unrecognised by every
// dialect — so an unknown dialect (undefined) defaults to false/off for each, not true.
const HASH_COMMENT_DIALECTS = new Set<SqlDialect>(['mysql', 'clickhouse']);

/** MySQL, MariaDB and ClickHouse also start a line comment with `#`. */
export function hashCommentsFor(dialect: SqlDialect | undefined): boolean {
  return dialect !== undefined && HASH_COMMENT_DIALECTS.has(dialect);
}

/** Postgres nests its block comments; no other dialect here does. */
function nestedBlockCommentsFor(dialect: SqlDialect | undefined): boolean {
  return dialect === 'postgres';
}

/** SQLite (and SQL Server) accept a `[bracket]`-quoted identifier. */
function bracketIdentifiersFor(dialect: SqlDialect | undefined): boolean {
  return dialect === 'sqlite';
}

/** Postgres's `E'...'`/`e'...'` escape-string syntax. */
function postgresEscapeStringsFor(dialect: SqlDialect | undefined): boolean {
  return dialect === 'postgres';
}

/** The six lookups above as the per-dialect lexical-options literal split/lint/format/tokenize
 *  callers use. Every field is a resolved boolean (`SqlLexOptions`, not the all-optional
 *  `SqlScanOptions`). A caller adding a dialect-independent option (`slashSlashComments` for a
 *  MongoDB console in OperationsPanel.vue/format.ts/ConsoleView.vue) spreads this, then adds it. */
export function lexOptionsFor(dialect: SqlDialect | undefined): SqlLexOptions {
  return {
    backslashEscapes: backslashEscapesFor(dialect),
    dollarQuoting: dollarQuotingFor(dialect),
    hashComments: hashCommentsFor(dialect),
    nestedBlockComments: nestedBlockCommentsFor(dialect),
    bracketIdentifiers: bracketIdentifiersFor(dialect),
    postgresEscapeStrings: postgresEscapeStringsFor(dialect),
    compoundBlocks: dialect === 'sqlite' || dialect === 'mysql',
    delimiterDirective: dialect === 'mysql',
  };
}

// Generated string literals (Filter by this value, FK navigation, Copy as INSERT) must escape
// backslashes via backslashEscapesFor, as sql-split.ts/sqlLint.ts quote scanning does. On
// MySQL/MariaDB/ClickHouse an unescaped backslash fails to match (`\n` reads as a newline) or
// leaves an unterminated literal (a value ending in `\`): the literal half of the identifier fix.
export function quoteLiteral(dialect: SqlDialect | undefined, value: string): string {
  const escaped = backslashEscapesFor(dialect) ? value.replace(/\\/g, '\\\\') : value;
  return `'${escaped.replace(/'/g, "''")}'`;
}

// A short, curated set of the reserved words most likely to collide with a real column name —
// not exhaustive (a full per-dialect reserved-word list runs to hundreds of entries and shifts
// with engine version); the same "curated, not exhaustive" call the WHERE/ORDER BY
// vocabularies make.
const COMMON_RESERVED = new Set([
  'select',
  'from',
  'where',
  'order',
  'group',
  'by',
  'and',
  'or',
  'not',
  'null',
  'table',
  'index',
  'key',
  'primary',
  'foreign',
  'references',
  'default',
  'check',
  'as',
  'in',
  'is',
  'like',
  'between',
  'exists',
  'union',
  'all',
  'distinct',
  'insert',
  'update',
  'delete',
  'create',
  'drop',
  'alter',
  'grant',
  'revoke',
  'user',
  'column',
  'value',
  'values',
  'limit',
  'offset',
  'join',
  'on',
  'case',
  'when',
  'then',
  'else',
  'end',
  'true',
  'false',
]);

const BARE_SAFE_RE = /^[a-z_][a-z0-9_]*$/;

/** False for a bare-safe, non-reserved lowercase identifier — those are inserted unquoted by a
 *  completion accept. The bare-identifier grammar itself doesn't vary between postgres/mysql
 *  (only the quote character quoteIdent picks does), so `dialect` is accepted for symmetry with
 *  quoteIdent and future divergence, not used today. */
export function identNeedsQuoting(_dialect: SqlDialect | undefined, name: string): boolean {
  return !BARE_SAFE_RE.test(name) || COMMON_RESERVED.has(name.toLowerCase());
}
