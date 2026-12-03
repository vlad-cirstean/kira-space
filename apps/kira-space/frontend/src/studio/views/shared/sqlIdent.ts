// quoteIdent lives here (shared with grid/filterCompletion.ts) so the backtick/double-quote split has one definition.
// Trust boundary as grid/menu.ts: generated as literal SQL text, never validated against the column type.
//
// A quoting-and-grammar family: MariaDB and MySQL share the 'mysql' dialect. sqlDialectFor is the one place that
// decides; a kind missing from an inline check falls to `undefined`, which quoteIdent reads as double-quote, emitting
// invalid MySQL identifiers.
import type { ConnectionKind } from '@shared/domain/connection';
import type { SqlLexOptions } from '@shared/domain/sqlLex';

// SQLite double-quotes identifiers but has its own lang-sql dialect, so it is not 'postgres'. ClickHouse
// backtick-quotes like mysql (BACKTICK_DIALECTS) with its own grammar.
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
    // ClickHouse reads backtick identifiers with string-literal backslash escapes (clickhouse/read.go quoteIdent);
    // MySQL does not. Doubling backticks alone lets a name containing `\` escape the closing backtick: escape `\`
    // first, then double backticks. NUL has no quoted spelling (Go panics): stripped, since this builds SQL text for
    // the user to see.
    const safe =
      dialect === 'clickhouse' ? name.split('\u0000').join('').replace(/\\/g, '\\\\') : name;
    return `\`${safe.replace(/`/g, '``')}\``;
  }
  return `"${name.replace(/"/g, '""')}"`;
}

// A backslash in a standard SQL single-quoted literal is ordinary; only MySQL/MariaDB/ClickHouse treat it as an
// escape. sql-split.ts/sqlLint.ts quote scanning needs the regime, or a Postgres/SQLite literal ending in `\` reads
// its closing quote as escaped.
const BACKSLASH_ESCAPE_DIALECTS = new Set<SqlDialect>(['mysql', 'clickhouse']);

/** True when `dialect`'s string literals treat a backslash as an escape; undefined (no SQL dialect, e.g. Mongo/Redis
 *  console) defaults to `true`. */
function backslashEscapesFor(dialect: SqlDialect | undefined): boolean {
  return dialect === undefined || BACKSLASH_ESCAPE_DIALECTS.has(dialect);
}

// Dollar-quote scanning (`$$...$$`, `$tag$...$tag$`) in sql-split.ts/sqlLint.ts is Postgres-only: elsewhere a MySQL
// identifier with two `$` reads as an unclosed tag and swallows the document into one statement. `undefined` keeps
// the universal behaviour.
function dollarQuotingFor(dialect: SqlDialect | undefined): boolean {
  return dialect === undefined || dialect === 'postgres';
}

// New lexical forms, one helper each like backslashEscapesFor/dollarQuotingFor; with no universal behaviour to
// preserve, an unknown dialect defaults to off.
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

/** The six lookups above as the per-dialect lexical-options literal for split/lint/format/tokenize callers (all
 *  fields resolved booleans, `SqlLexOptions`). A caller adding a dialect-independent option spreads this, then adds
 *  it. */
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

// Generated string literals (Filter by this value, FK navigation, Copy as INSERT) must escape backslashes via
// backslashEscapesFor: on MySQL/MariaDB/ClickHouse an unescaped one fails to match (`\n` reads as a newline) or
// leaves a literal unterminated.
export function quoteLiteral(dialect: SqlDialect | undefined, value: string): string {
  const escaped = backslashEscapesFor(dialect) ? value.replace(/\\/g, '\\\\') : value;
  return `'${escaped.replace(/'/g, "''")}'`;
}

// Curated, not exhaustive: the reserved words most likely to collide with a column name; a full per-dialect list is
// hundreds of entries and shifts with engine version.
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

/** False for a bare-safe, non-reserved lowercase identifier (inserted unquoted by a completion accept). `dialect` is
 *  unused today: the bare grammar does not vary, kept for symmetry with quoteIdent. */
export function identNeedsQuoting(_dialect: SqlDialect | undefined, name: string): boolean {
  return !BARE_SAFE_RE.test(name) || COMMON_RESERVED.has(name.toLowerCase());
}
