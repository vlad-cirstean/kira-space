import type { ConnectionKind } from '@shared/domain/connection';
import { MONGO_CONSOLE_METHODS } from '@shared/domain/console';
import type { EditorLanguageId } from '@shared/domain/editor';
import { type SqlStatement, splitSqlScript } from '@shared/domain/sqlSplit';
import { errorText } from '@workbench/bridge/codedError';
import type { CatalogReason } from '../../beautify';
import { beautifyShellText } from '../shared/document/ejson';
import { hashCommentsFor, lexOptionsFor, sqlDialectFor } from '../shared/sqlIdent';
import { findMatchingParen, MONGO_STATEMENT_RE, splitTopLevelArgs } from './mongoStatement';

/** true for the five SQL kinds and MongoDB — the only consoles with a real formatter behind
 * them. Redis's statements are a flat token list with nothing to reformat, and
 *  kafka/sqs/s3 have no console at all. */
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

// Keyed on ConnectionKind, not on sqlIdent.ts's own SqlDialect union — that union
// deliberately collapses MariaDB and MySQL into one 'mysql' member for quoting/grammar reasons
// (sqlIdent.ts:6-15) that don't apply to a formatter, and sql-formatter ships them as separate
// dialects.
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

// keywordCase stays at the library default 'preserve' rather than the app's own uppercase
// completion house style (languages.ts) — 'upper' rewrites an unquoted identifier that collides
// with a keyword (e.g. a `database` column becomes `DATABASE`), which is silently wrong for
// ClickHouse's case-sensitive identifiers.
const SQL_FORMAT_OPTIONS = {
  tabWidth: 2,
  useTabs: false,
  keywordCase: 'preserve',
  identifierCase: 'preserve',
  linesBetweenQueries: 1,
} as const;

// F5: a parse failure throws an Error whose message is a multi-thousand-character nearley
// expectation dump — only its first line ("Parse error at token: «EOF» at line 1 column 23") is
// ever fit to show a user.
function firstLine(message: string): string {
  const idx = message.indexOf('\n');
  return idx === -1 ? message : message.slice(0, idx);
}

// One statement's own text, matched, method-checked and argument-beautified the same way
// lintMongoConsole (lint.ts) already walks it — a format refusal here uses the linter's own
// wording so a diagnostic and a format refusal never contradict each other.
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
  // The return below rebuilds the statement from collection/method/args alone, so anything after
  // the closing paren (a chained `.limit(5)`, a trailing comment) was silently dropped. The Go
  // console rejects trailing content (mongo/console.go), so refusing here keeps the statement
  // verbatim, as every other refusal in this function does.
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

// `stmt.text` never carries its own ';'. When a formatted statement's last line ends in a line
// comment (sql-formatter keeps a trailing `--`/`#` comment last; a failed statement is emitted
// verbatim), a plain join(';\n\n') puts the ';' inside that comment and the splitter then sees one
// statement instead of two, so Format changed what Run all executes and a second Format could not
// undo it. Mirrors adapters.JoinConsoleStatements' fix for the same defect: an extra '\n' moves
// the ';' onto its own line. A false positive (prefix text inside a string literal) only adds a
// blank line: a cheap substring check, not a lexical scan, the same trade-off.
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
  /** False only when NOTHING formatted (the all-broken behaviour, preserved for
   *  tests/ui/console-format.spec.ts's all-broken case: text untouched, one reason shown). True
   *  whenever at least one statement formatted, even if others didn't — a broken neighbour no
   *  longer takes the whole press down with it. */
  ok: boolean;
  /** Present only when `ok` is false, mirroring BeautifyResult's own `reason` — the P13-era
   *  single-statement callers (formatConsoleText's own unit tests) still read this. */
  reason?: CatalogReason;
  /** One entry per statement Format could not touch — empty when every statement formatted (the
   *  common case) or when the whole document is whitespace-only. */
  failures: FormatFailure[];
}

// Every statement that formats, formats; one the grammar rejects is emitted verbatim, in place, so
// the statement count and caret-by-index mapping survive. Splits with the same splitter and options
// as Run all (ConsoleView.runAll's `splitSqlStatements`), so the two never disagree on what a
// statement is, and rejoins with `;\n\n` (formatMongo's separator, and sql-formatter's
// `linesBetweenQueries: 1`).
export async function formatConsoleText(kind: ConnectionKind, text: string): Promise<FormatResult> {
  if (text.trim().length === 0) return { text, ok: true, failures: [] };

  const dialect = sqlDialectFor(kind);
  // P108 Part 11 F4: the same per-dialect lexical options ConsoleView.vue's own splitOptionsFor
  // pairs for Run all — Format must never split a document differently than the run it formats
  // for, or the caret-by-index mapping below points at the wrong statement.
  const { statements, directives } = splitSqlScript(text, {
    ...lexOptionsFor(dialect),
    slashSlashComments: kind === 'mongodb',
  });
  if (statements.length === 0) return { text, ok: true, failures: [] };

  // One statement's own text in, its formatted text or a failure reason out — resolved once,
  // outside the map below, so the SQL branch's mod/dialect lookup (an async import, a per-kind
  // table lookup) happens exactly once regardless of how many statements there are.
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
  // `splitSqlStatements` slices up to, not through, each terminator, so `stmt.text` never carries
  // its own ';' and a plain join(';\n\n') emits N-1 semicolons, deleting the document's last on every
  // press. The terminator is a property of the source, not the join: a document that ended in ';'
  // still does, one that did not still does not.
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
