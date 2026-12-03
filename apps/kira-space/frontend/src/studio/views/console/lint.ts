import type { ConnectionKind } from '@shared/domain/connection';
import { MONGO_CONSOLE_METHODS } from '@shared/domain/console';
import { lintSql } from '@shared/domain/sqlLint';
import { splitSqlStatements } from '@shared/domain/sqlSplit';
import { t } from '@theme/i18n';
import type { ConsoleDiagnostic } from '../../editor/diagnostics';
import { tryParseShellText } from '../shared/document/ejson';
import { lexOptionsFor, type SqlDialect, sqlDialectFor } from '../shared/sqlIdent';
import type { DdlSchema } from './ddl';
import { findMatchingParen, MONGO_STATEMENT_RE, splitTopLevelArgs } from './mongoStatement';
import { ddlDiagnostics } from './sqlDiagnostics';

// lintSql's lexical checks first, then (with a non-empty DdlSchema) DDL warnings on top; a lexically broken statement
// still gets DDL diagnostics since Lezer's recovery never throws.
function lintSqlConsole(
  dialect: SqlDialect | undefined,
  schema: DdlSchema | undefined,
): (text: string) => ConsoleDiagnostic[] {
  // Same per-dialect lexical options as format.ts, sql-split and sqlNodes: a diagnostic must agree with
  // Run/Format/hover on a statement's shape.
  const lexOptions = lexOptionsFor(dialect);
  return (text) => {
    const lexical = lintSql(text, lexOptions);
    if (!dialect || !schema || schema.tables.length === 0) return lexical;
    return [...lexical, ...ddlDiagnostics(dialect, text, schema)];
  };
}

const MONGO_BRACKET_PAIRS: Record<string, string> = { ')': '(', ']': '[', '}': '{' };

// A `//` line comment starting at `text[i]` — returns the index just past it (the newline itself,
// if any, is left for the main loop's own default `i++`, matching the pre-extraction behaviour).
function skipLineComment(text: string, i: number): number {
  let j = i;
  while (j < text.length && text[j] !== '\n') j++;
  return j;
}

// A `/* */` block comment starting at `text[i]` — returns the index just past it (EOF if unclosed).
function skipBlockComment(text: string, i: number): number {
  const end = text.indexOf('*/', i + 2);
  return end === -1 ? text.length : end + 2;
}

// Index of the first character that is not whitespace or a `//` / `/* */` comment.
function skipLeadingTrivia(text: string): number {
  let i = 0;
  while (i < text.length) {
    if (/\s/.test(text[i])) i++;
    else if (text[i] === '/' && text[i + 1] === '/') i = skipLineComment(text, i);
    else if (text[i] === '/' && text[i + 1] === '*') i = skipBlockComment(text, i);
    else break;
  }
  return i;
}

// Single/double-quoted run at `text[i]`; `\` escapes. `next` is one past the closing quote when `closed`, else
// `text.length`.
function scanStringLiteral(text: string, i: number): { next: number; closed: boolean } {
  const quote = text[i];
  const n = text.length;
  let j = i + 1;
  while (j < n) {
    if (text[j] === '\\') {
      j += 2;
      continue;
    }
    if (text[j] === quote) return { next: j + 1, closed: true };
    j++;
  }
  return { next: n, closed: false };
}

// Exported for its own direct table-driven test (P94 pass 3 §6 item 1) — this function had zero
// prior coverage, direct or indirect, before that pass's refactor.
export function lintMongoBrackets(text: string): ConsoleDiagnostic[] {
  const issues: ConsoleDiagnostic[] = [];
  const stack: Array<{ ch: string; pos: number }> = [];
  const n = text.length;
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (c === '/' && text[i + 1] === '/') {
      i = skipLineComment(text, i);
      continue;
    }
    if (c === '/' && text[i + 1] === '*') {
      i = skipBlockComment(text, i);
      continue;
    }
    if (c === "'" || c === '"') {
      const start = i;
      const { next, closed } = scanStringLiteral(text, i);
      i = next;
      if (!closed) {
        issues.push({
          from: start,
          to: n,
          severity: 'error',
          message: t('shared.sqlLint.unterminatedString.error'),
        });
        return issues;
      }
      continue;
    }
    if (c === '(' || c === '[' || c === '{') {
      stack.push({ ch: c, pos: i });
      i++;
      continue;
    }
    if (c === ')' || c === ']' || c === '}') {
      const top = stack[stack.length - 1];
      if (top && top.ch === MONGO_BRACKET_PAIRS[c]) stack.pop();
      else
        issues.push({
          from: i,
          to: i + 1,
          severity: 'error',
          message: t('studio.console.lint.unmatched.error', { char: c }),
        });
      i++;
      continue;
    }
    i++;
  }
  for (const { pos, ch } of stack) {
    issues.push({
      from: pos,
      to: pos + 1,
      severity: 'error',
      message: t('studio.console.lint.unbalanced.error', { char: ch }),
    });
  }
  return issues;
}

// Shape and method checks use the same regex and MONGO_CONSOLE_METHODS as mongo/console.ts, with its wording
// verbatim, so a diagnostic never contradicts the adapter. Each top-level argument is validated by
// `tryParseShellText` (not JSON.parse: unquoted keys, single quotes, ObjectId(...) are valid shell input). Statements
// split as Run all/Format, so a later error is never hidden behind an earlier one.
function lintMongoConsole(text: string): ConsoleDiagnostic[] {
  if (text.trim().length === 0) return [];
  const statements = splitSqlStatements(text, {
    ...lexOptionsFor(undefined),
    slashSlashComments: true,
  });
  const issues: ConsoleDiagnostic[] = [];
  for (const stmt of statements) {
    for (const d of lintMongoStatement(text.slice(stmt.start, stmt.end))) {
      issues.push({ ...d, from: d.from + stmt.start, to: d.to + stmt.start });
    }
  }
  return issues;
}

function lintMongoStatement(raw: string): ConsoleDiagnostic[] {
  const bracketIssues = lintMongoBrackets(raw);
  if (bracketIssues.length > 0) return bracketIssues;

  const lead = skipLeadingTrivia(raw);
  if (lead >= raw.length) return [];
  const text = raw.slice(lead);
  const shift = (d: ConsoleDiagnostic): ConsoleDiagnostic => ({
    ...d,
    from: d.from + lead,
    to: d.to + lead,
  });
  return lintMongoShape(text).map(shift);
}

function lintMongoShape(text: string): ConsoleDiagnostic[] {
  const match = MONGO_STATEMENT_RE.exec(text);
  if (!match) {
    return [
      {
        from: 0,
        to: text.length,
        severity: 'error',
        message: t('studio.console.format.mongoShape.error', {
          pattern: 'db.<collection>.<method>(…)',
        }),
      },
    ];
  }
  const [full, collection, method] = match;
  if (!MONGO_CONSOLE_METHODS.includes(method)) {
    const from = full.lastIndexOf(method);
    return [
      {
        from,
        to: from + method.length,
        severity: 'error',
        message: t('studio.console.format.mongoMethod.error', {
          method: `db.${collection}.${method}()`,
        }),
      },
    ];
  }

  const openParen = match.index + full.length - 1;
  const closeParen = findMatchingParen(text, openParen);
  for (const arg of splitTopLevelArgs(text, openParen + 1, closeParen)) {
    const leading = arg.text.search(/\S/);
    if (leading === -1) continue; // an empty argument (or trailing comma) is not this check's job
    const trimmed = arg.text.trim();
    const result = tryParseShellText(trimmed);
    if (!result.ok) {
      const from = arg.from + leading;
      return [
        {
          from,
          to: from + trimmed.length,
          severity: 'error',
          message: t('studio.console.lint.invalidArgument.error', { offset: result.offset }),
        },
      ];
    }
  }
  return [];
}

// Redis rules: an unterminated quote reuses redis/console.ts's tokenizer wording; the multi-line warning documents a
// splitter bug left unfixed.
function lintRedisConsole(text: string): ConsoleDiagnostic[] {
  const n = text.length;
  let i = 0;
  while (i < n) {
    const c = text[i];
    if (c === "'" || c === '"') {
      const quote = c;
      const start = i;
      i++;
      let closed = false;
      while (i < n) {
        if (text[i] === '\\') {
          i += 2;
          continue;
        }
        if (text[i] === quote) {
          i++;
          closed = true;
          break;
        }
        i++;
      }
      if (!closed) {
        return [
          {
            from: start,
            to: n,
            severity: 'error',
            message: t('studio.console.lint.unterminatedQuote.error'),
          },
        ];
      }
      continue;
    }
    i++;
  }

  const issues: ConsoleDiagnostic[] = [];
  let offset = 0;
  for (const stmt of text.split(';')) {
    const nonEmptyLines = stmt.split('\n').filter((l) => l.trim().length > 0);
    if (nonEmptyLines.length > 1) {
      issues.push({
        from: offset,
        to: offset + stmt.length,
        severity: 'warning',
        message: t('studio.console.lint.newlineSeparated.error'),
      });
    }
    offset += stmt.length + 1;
  }
  return issues;
}

/** undefined for kinds with no console (a mounted ConsoleView never has one: `caps.sql` gates the tab). `schema` is
 *  consulted for SQL only. */
export function consoleLintSource(
  kind: ConnectionKind | undefined,
  schema?: DdlSchema,
): ((doc: string) => ConsoleDiagnostic[]) | undefined {
  if (kind === 'mongodb') return lintMongoConsole;
  if (kind === 'redis') return lintRedisConsole;
  const dialect = sqlDialectFor(kind);
  if (dialect) return lintSqlConsole(dialect, schema);
  return undefined;
}
