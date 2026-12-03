// `quoteIdent` lives here so quoting has one definition. Generated SQL is never validated.
// `sqlDialectFor` decides: a missed kind emits invalid MySQL identifiers.
import type { ConnectionKind } from '@shared/domain/connection';
import type { SqlLexOptions } from '@shared/domain/sqlLex';

// SQLite double-quotes identifiers but has its own lang-sql dialect, so it is not 'postgres'.
// ClickHouse backtick-quotes like mysql.
export type SqlDialect = 'postgres' | 'mysql' | 'sqlite' | 'clickhouse';

/** undefined for a kind with no SQL surface or no connection. */
export function sqlDialectFor(kind: ConnectionKind | undefined): SqlDialect | undefined {
  if (kind === 'postgres') return 'postgres';
  if (kind === 'mariadb' || kind === 'mysql') return 'mysql';
  if (kind === 'sqlite') return 'sqlite';
  if (kind === 'clickhouse') return 'clickhouse';
  return undefined;
}

// A set so a future backtick dialect needs one line.
const BACKTICK_DIALECTS = new Set<SqlDialect>(['mysql', 'clickhouse']);

export function quoteIdent(dialect: SqlDialect | undefined, name: string): string {
  if (dialect && BACKTICK_DIALECTS.has(dialect)) {
    // ClickHouse reads backtick identifiers with backslash escapes; MySQL does not. Escape `\`
    // first, then double backticks. NUL has no quoted spelling: stripped.
    const safe =
      dialect === 'clickhouse' ? name.split('\u0000').join('').replace(/\\/g, '\\\\') : name;
    return `\`${safe.replace(/`/g, '``')}\``;
  }
  return `"${name.replace(/"/g, '""')}"`;
}

// A backslash in a standard SQL literal is ordinary; only MySQL/MariaDB/ClickHouse escape with it,
// so quote scanning needs the regime.
const BACKSLASH_ESCAPE_DIALECTS = new Set<SqlDialect>(['mysql', 'clickhouse']);

/**
 * True when `dialect`'s string literals treat a backslash as an escape; undefined (no SQL dialect)
 * defaults to `true`.
 */
function backslashEscapesFor(dialect: SqlDialect | undefined): boolean {
  return dialect === undefined || BACKSLASH_ESCAPE_DIALECTS.has(dialect);
}

// Dollar-quote scanning is Postgres-only: elsewhere an identifier with two `$` reads as an unclosed
// tag and swallows the document. `undefined` keeps the universal behaviour.
function dollarQuotingFor(dialect: SqlDialect | undefined): boolean {
  return dialect === undefined || dialect === 'postgres';
}

// An unknown dialect defaults to off: no universal behaviour to preserve.
const HASH_COMMENT_DIALECTS = new Set<SqlDialect>(['mysql', 'clickhouse']);

/** MySQL, MariaDB and ClickHouse also start a line comment with `#`. */
export function hashCommentsFor(dialect: SqlDialect | undefined): boolean {
  return dialect !== undefined && HASH_COMMENT_DIALECTS.has(dialect);
}

/** Postgres nests block comments; no other dialect here does. */
function nestedBlockCommentsFor(dialect: SqlDialect | undefined): boolean {
  return dialect === 'postgres';
}

/** SQLite (and SQL Server) accept `[bracket]`-quoted identifiers. */
function bracketIdentifiersFor(dialect: SqlDialect | undefined): boolean {
  return dialect === 'sqlite';
}

/** Postgres's `E'...'`/`e'...'` escape-string syntax. */
function postgresEscapeStringsFor(dialect: SqlDialect | undefined): boolean {
  return dialect === 'postgres';
}

/** The lookups above as per-dialect `SqlLexOptions` for split/lint/format/tokenize. */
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

// Generated string literals must escape backslashes via `backslashEscapesFor`: on
// MySQL/MariaDB/ClickHouse an unescaped one mismatches or leaves a literal unterminated.
export function quoteLiteral(dialect: SqlDialect | undefined, value: string): string {
  const escaped = backslashEscapesFor(dialect) ? value.replace(/\\/g, '\\\\') : value;
  return `'${escaped.replace(/'/g, "''")}'`;
}

// Curated, not exhaustive: a full per-dialect list is hundreds of entries and shifts with engine
// version.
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

/**
 * False for a bare-safe, non-reserved lowercase identifier (inserted unquoted). `dialect` is
 * unused, kept for symmetry with quoteIdent.
 */
export function identNeedsQuoting(_dialect: SqlDialect | undefined, name: string): boolean {
  return !BARE_SAFE_RE.test(name) || COMMON_RESERVED.has(name.toLowerCase());
}
