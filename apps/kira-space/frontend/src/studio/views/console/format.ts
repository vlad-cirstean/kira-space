import type { ConnectionKind } from '@shared/domain/connection';
import { MONGO_CONSOLE_METHODS } from '@shared/domain/console';
import type { EditorLanguageId } from '@shared/domain/editor';
import { type SqlStatement, splitSqlScript } from '@shared/domain/sqlSplit';
import { errorText } from '@workbench/bridge/codedError';
import type { CatalogReason } from '../../beautify';
import { beautifyShellText } from '../shared/document/ejson';
import { hashCommentsFor, lexOptionsFor, sqlDialectFor } from '../shared/sqlIdent';
import { findMatchingParen, MONGO_STATEMENT_RE, splitTopLevelArgs } from './mongoStatement';

/** True for the five SQL kinds and MongoDB, the only consoles with a real formatter; Redis is a flat token list,
 *  kafka/sqs/s3 have no console. */
export function canFormatConsole(kind: ConnectionKind | undefined): boolean {
  return kind === 'mongodb' || sqlDialectFor(kind) !== undefined;
}

/** The editor language a console of this kind uses. */
export function consoleLanguageFor(kind: ConnectionKind | undefined): EditorLanguageId {
  if (kind === 'mongodb') return 'mongo';
  if (kind === 'redis') return 'redis';
  if (sqlDialectFor(kind) !== undefined) return 'sql';
  return 'plain';
}

type SqlFormatterModule = typeof import('./sqlFormatterEntry');

// Memoised so only the first Format press ever pays the import cost.
let sqlFormatterModule: Promise<SqlFormatterModule> | undefined;
function loadSqlFormatter(): Promise<SqlFormatterModule> {
  sqlFormatterModule ??= import('./sqlFormatterEntry').catch((e: unknown) => {
    sqlFormatterModule = undefined;
    throw e;
  });
  return sqlFormatterModule;
}

// Keyed on ConnectionKind, not sqlIdent's SqlDialect: that union collapses MariaDB and MySQL, which sql-formatter
// ships separately.
function formatterDialectFor(mod: SqlFormatterModule, kind: ConnectionKind) {
  switch (kind) {
    case 'postgres':
      return mod.postgresql;
    case 'mariadb':
      return mod.mariadb;
    case 'mysql':
      return mod.mysql;
    case 'sqlite':
      return mod.sqlite;
    case 'clickhouse':
      return mod.clickhouse;
    default:
      return undefined;
  }
}

// keywordCase stays 'preserve': 'upper' rewrites an identifier colliding with a keyword (a `database` column becomes
// `DATABASE`), wrong for ClickHouse's case-sensitive identifiers.
const SQL_FORMAT_OPTIONS = {
  tabWidth: 2,
  useTabs: false,
  keywordCase: 'preserve',
  identifierCase: 'preserve',
  linesBetweenQueries: 1,
} as const;

// A parse failure's message is a multi-thousand-character nearley dump: only the first line is fit to show.
function firstLine(message: string): string {
  const idx = message.indexOf('\n');
  return idx === -1 ? message : message.slice(0, idx);
}

// One statement matched, method-checked and argument-beautified as lintMongoConsole walks it; refusals use the
// linter's wording so they never contradict.
function formatMongoStatement(
  stmt: string,
): { text: string; reason?: undefined } | { reason: CatalogReason } {
  const match = MONGO_STATEMENT_RE.exec(stmt);
  if (!match)
    return {
      reason: {
        key: 'studio.console.format.mongoShape.error',
        params: { pattern: 'db.<collection>.<method>(…)' },
      },
    };
  const [full, collection, method] = match;
  if (!MONGO_CONSOLE_METHODS.includes(method)) {
    return {
      reason: {
        key: 'studio.console.format.mongoMethod.error',
        params: { method: `db.${collection}.${method}()` },
      },
    };
  }

  const openParen = match.index + full.length - 1;
  const closeParen = findMatchingParen(stmt, openParen);
  // The return rebuilds from collection/method/args, dropping a chained `.limit(5)` or trailing comment; the Go
  // console rejects trailing content, so refuse and keep the statement verbatim.
  if (stmt.slice(closeParen + 1).trim().length > 0) {
    return { reason: { key: 'studio.console.format.trailing.error' } };
  }
  const rawArgs = splitTopLevelArgs(stmt, openParen + 1, closeParen)
    .map((a) => a.text.trim())
    .filter((t) => t.length > 0);

  const args: string[] = [];
  for (const raw of rawArgs) {
    const result = beautifyShellText(raw, 'indented');
    if (!result.ok)
      return { reason: result.reason ?? { key: 'studio.console.format.invalidArgument.error' } };
    args.push(result.text);
  }

  if (args.length === 0) return { text: `db.${collection}.${method}()` };
  if (args.length === 1) return { text: `db.${collection}.${method}(${args[0]})` };

  // Two or more arguments: one per line at indent 2, each argument's own continuation lines
  // shifted by the same two spaces (mongosh's own rendering of an updateOne/aggregate call).
  const indented = args
    .map((arg) =>
      arg
        .split('\n')
        .map((line) => `  ${line}`)
        .join('\n'),
    )
    .join(',\n');
  return { text: `db.${collection}.${method}(\n${indented}\n)` };
}

// `stmt.text` never carries its ';'. If the last line ends in a line comment, a plain join(';\n\n') puts the ';'
// inside it and the splitter sees one statement, so Format changed what Run all executes. An extra '\n' moves the ';'
// to its own line (as adapters.JoinConsoleStatements); a substring check suffices, a false positive only adds a blank
// line.
export function joinFormattedStatements(
  statements: readonly string[],
  hashComments: boolean,
): string {
  return statements
    .map((stmt, index) =>
      index !== statements.length - 1 && endsInLineComment(stmt, hashComments) ? `${stmt}\n` : stmt,
    )
    .join(';\n\n');
}

function endsInLineComment(stmt: string, hashComments: boolean): boolean {
  const lastLine = stmt.slice(stmt.lastIndexOf('\n') + 1);
  return lastLine.includes('--') || (hashComments && lastLine.includes('#'));
}

// Script with `DELIMITER` lines (MySQL/MariaDB): directives stay in place and each statement keeps
// its own terminator, so the output re-splits to the same statements and delimiters.
function rebuildWithDirectives(
  text: string,
  statements: readonly SqlStatement[],
  formatted: readonly string[],
  directives: readonly { start: number; end: number }[],
  hashComments: boolean,
): string {
  const items = [
    ...statements.map((stmt, index) => ({ start: stmt.start, stmt, index })),
    ...directives.map((d) => ({ start: d.start, line: text.slice(d.start, d.end).trim() })),
  ].sort((a, b) => a.start - b.start);
  let out = '';
  let prevWasDirective = false;
  for (const item of items) {
    if (out.length > 0) out += prevWasDirective ? '\n' : '\n\n';
    if ('line' in item) {
      out += item.line;
      prevWasDirective = true;
      continue;
    }
    prevWasDirective = false;
    const body = formatted[item.index] ?? item.stmt.text;
    const delimiter = item.stmt.delimiter ?? ';';
    if (!text.startsWith(delimiter, item.stmt.end)) {
      out += body;
      continue;
    }
    out += endsInLineComment(body, hashComments) ? `${body}\n${delimiter}` : `${body}${delimiter}`;
  }
  return out;
}

interface FormatFailure {
  /** Which statement, 0-based — the same index D12's caret mapping walks the before/after split
   *  by. */
  index: number;
  reason: CatalogReason;
}

export interface FormatResult {
  text: string;
  /** False only when NOTHING formatted (text untouched, one reason shown); true when any statement formatted, so a
   *  broken neighbour does not take the press down. */
  ok: boolean;
  /** Present only when `ok` is false, mirroring BeautifyResult's own `reason` — the P13-era
   *  single-statement callers (formatConsoleText's own unit tests) still read this. */
  reason?: CatalogReason;
  /** One entry per statement Format could not touch — empty when every statement formatted (the
   *  common case) or when the whole document is whitespace-only. */
  failures: FormatFailure[];
}

// Each statement that formats, formats; a rejected one is emitted verbatim so statement count and caret-by-index
// mapping survive. Splits as Run all (`splitSqlStatements`), rejoins with `;\n\n`.
export async function formatConsoleText(kind: ConnectionKind, text: string): Promise<FormatResult> {
  if (text.trim().length === 0) return { text, ok: true, failures: [] };

  const dialect = sqlDialectFor(kind);
  // Same per-dialect lexical options as ConsoleView.vue's `splitOptionsFor`: Format must split exactly as the run
  // it formats for, or the caret mapping points at the wrong statement.
  const { statements, directives } = splitSqlScript(text, {
    ...lexOptionsFor(dialect),
    slashSlashComments: kind === 'mongodb',
  });
  if (statements.length === 0) return { text, ok: true, failures: [] };

  // Resolve once outside the map so the SQL dialect lookup (async import) happens once, not per statement.
  let formatOne: (
    stmtText: string,
  ) => { text: string; reason?: undefined } | { reason: CatalogReason };
  if (kind === 'mongodb') {
    formatOne = formatMongoStatement;
  } else {
    const mod = await loadSqlFormatter();
    const sqlDialectObject = formatterDialectFor(mod, kind);
    if (!sqlDialectObject) {
      return {
        text,
        ok: false,
        reason: { key: 'studio.console.format.nothingToFormat.error' },
        failures: statements.map((_, index) => ({
          index,
          reason: { key: 'studio.console.format.nothingToFormat.error' },
        })),
      };
    }
    formatOne = (stmtText) => {
      try {
        return {
          text: mod.formatDialect(stmtText, { dialect: sqlDialectObject, ...SQL_FORMAT_OPTIONS }),
        };
      } catch (err) {
        const message = errorText(err);
        return {
          reason: {
            key: 'studio.console.format.engine.error',
            params: { message: firstLine(message) },
          },
        };
      }
    };
  }

  const failures: FormatFailure[] = [];
  const out = statements.map((stmt, index) => {
    const result = formatOne(stmt.text);
    if (result.reason !== undefined) {
      failures.push({ index, reason: result.reason });
      return stmt.text;
    }
    return result.text;
  });

  if (failures.length === statements.length) {
    return { text, ok: false, reason: failures[0]?.reason, failures };
  }
  // `splitSqlStatements` slices up to each terminator, so a plain join emits N-1 semicolons and deletes the last on
  // every press; the terminator belongs to the source.
  if (directives.length > 0) {
    const rebuilt = rebuildWithDirectives(
      text,
      statements,
      out,
      directives,
      hashCommentsFor(dialect),
    );
    return { text: rebuilt, ok: true, failures };
  }
  const endedWithTerminator = /;\s*$/.test(text);
  const joined = joinFormattedStatements(out, hashCommentsFor(dialect));
  return { text: endedWithTerminator ? `${joined};` : joined, ok: true, failures };
}
