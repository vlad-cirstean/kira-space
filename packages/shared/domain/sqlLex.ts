export interface SqlLexOptions {
  /** Whether a backslash escapes the next character inside a quoted run: true for MySQL/MariaDB/ClickHouse, false for standard-SQL dialects (Postgres, SQLite), where only a doubled quote escapes.
   *  `resolveLexOptions` defaults this to true for an unknown dialect. */
  backslashEscapes: boolean;
  /** Whether `$$.../$tag$...$tag$` opens a Postgres dollar-quoted string. `$` is a legal identifier character on MySQL/MariaDB, so two in an identifier would read as an unterminated tag and swallow the document.
   *  `resolveLexOptions` defaults this to true for an unknown dialect. */
  dollarQuoting: boolean;
  /** MySQL, MariaDB and ClickHouse also start a line comment with `#`; undefined/false leaves `#` ordinary (every other dialect and the unknown-dialect default). */
  hashComments?: boolean;
  /** Mongo's JS-shell console syntax starts a line comment with `//`; no SQL dialect here opts in, since `//` is not comment syntax in any of them. */
  slashSlashComments?: boolean;
  /** Postgres nests its block comments (an inner `/*` bumps the nesting depth) — every other
   *  dialect here does not: the first close always ends the comment regardless of an inner open. */
  nestedBlockComments?: boolean;
  /** SQLite (and SQL Server) accept a `[bracket]`-quoted identifier — a doubled `]]` inside
   *  escapes a literal `]`, mirroring the doubled-quote escape every other quote kind here uses. */
  bracketIdentifiers?: boolean;
  /** Postgres's `E'...'` escape strings honour backslash escapes regardless of `backslashEscapes` (false for an ordinary `'...'` under standard_conforming_strings);
   *  only examined for a single-quoted run whose `E`/`e` is a standalone token, not the tail of a longer identifier. */
  postgresEscapeStrings?: boolean;
  /** SQLite triggers and MySQL/MariaDB routines, triggers and events carry a `BEGIN ... END` body
   *  whose inner `;` do not end the `CREATE` statement; the splitter keeps the block whole. */
  compoundBlocks?: boolean;
  /** MySQL/MariaDB client `DELIMITER <token>` directive: the splitter consumes it and switches its
   *  statement terminator. Server never sees it. */
  delimiterDirective?: boolean;
}

/** The public, all-optional shape `lintSql`/`splitSqlStatements`/`tokenizeSql`'s own callers pass
 *  in — `resolveLexOptions` below fills in the two defaulted fields. */
export type SqlScanOptions = Partial<SqlLexOptions>;

export function resolveLexOptions(options?: SqlScanOptions): SqlLexOptions {
  return {
    backslashEscapes: options?.backslashEscapes ?? true,
    dollarQuoting: options?.dollarQuoting ?? true,
    hashComments: options?.hashComments,
    slashSlashComments: options?.slashSlashComments,
    nestedBlockComments: options?.nestedBlockComments,
    bracketIdentifiers: options?.bracketIdentifiers,
    postgresEscapeStrings: options?.postgresEscapeStrings,
    compoundBlocks: options?.compoundBlocks,
    delimiterDirective: options?.delimiterDirective,
  };
}

export type SqlLexSpanKind =
  | 'lineComment'
  | 'blockComment'
  | 'quote'
  | 'dollarQuote'
  | 'bracketIdent';

export interface SqlLexSpan {
  kind: SqlLexSpanKind;
  /** Inclusive start (the opening delimiter's own first character). */
  start: number;
  /** Exclusive end — one past the closing delimiter, or the source length when unterminated. */
  end: number;
  /** False only when the span ran to EOF without a closing delimiter; never a thrown error (R2), so the caller decides what that means. */
  closed: boolean;
  /** `kind === 'quote'` only: which of `'`/`"`/`` ` `` opened it, so sql-tokens.ts can tell String from QuotedIdentifier without re-reading `source[start]`. */
  quoteChar?: string;
}

/** `scanSqlSpan`'s span kinds, one scanner each; the parent dispatches on the first character(s). `openerLen` is 1 for `#`, 2 for `--`/`//`. */
function scanLineComment(source: string, i: number, n: number, openerLen: number): SqlLexSpan {
  let j = i + openerLen;
  while (j < n && source[j] !== '\n') j++;
  return { kind: 'lineComment', start: i, end: j, closed: true };
}

// Every other dialect here passes `nested: false` and keeps the original non-nesting scan.
function scanBlockComment(source: string, i: number, n: number, nested: boolean): SqlLexSpan {
  let depth = 1;
  let j = i + 2;
  while (j < n && depth > 0) {
    if (nested && source[j] === '/' && source[j + 1] === '*') {
      depth++;
      j += 2;
      continue;
    }
    if (source[j] === '*' && source[j + 1] === '/') {
      depth--;
      j += 2;
      continue;
    }
    j++;
  }
  if (depth > 0) return { kind: 'blockComment', start: i, end: n, closed: false };
  return { kind: 'blockComment', start: i, end: j, closed: true };
}

// SQLite/SQL Server `[bracket]` quoted identifier — `]]` inside doubles as an escaped `]`,
// the same doubled-delimiter escape scanQuotedRun's own '/"/` runs use.
function scanBracketIdent(source: string, i: number, n: number): SqlLexSpan {
  let j = i + 1;
  let closed = false;
  while (j < n) {
    if (source[j] === ']') {
      if (source[j + 1] === ']') {
        j += 2;
        continue;
      }
      j++;
      closed = true;
      break;
    }
    j++;
  }
  return { kind: 'bracketIdent', start: i, end: j, closed };
}

function isIdentChar(ch: string | undefined): boolean {
  return ch !== undefined && /[A-Za-z0-9_]/.test(ch);
}

function scanQuotedRun(
  source: string,
  i: number,
  n: number,
  quote: string,
  backslashEscapes: boolean,
): SqlLexSpan {
  let j = i + 1;
  let closed = false;
  while (j < n) {
    if (backslashEscapes && source[j] === '\\') {
      j += 2;
      continue;
    }
    if (source[j] === quote) {
      if (source[j + 1] === quote) {
        j += 2;
        continue;
      }
      j++;
      closed = true;
      break;
    }
    j++;
  }
  return { kind: 'quote', start: i, end: Math.min(j, n), closed, quoteChar: quote };
}

// Postgres dollar-quoting: $$ ... $$ or $tag$ ... $tag$. `null` when `source[i]` isn't the start
// of one (the caller falls through to "no span here").
function scanDollarQuote(source: string, i: number, n: number): SqlLexSpan | null {
  const match = /^\$([A-Za-z_][A-Za-z0-9_]*)?\$/.exec(source.slice(i));
  if (!match) return null;
  const tag = match[0];
  const closeIdx = source.indexOf(tag, i + tag.length);
  if (closeIdx < 0) return { kind: 'dollarQuote', start: i, end: n, closed: false };
  return { kind: 'dollarQuote', start: i, end: closeIdx + tag.length, closed: true };
}

/** Scans one of the four spans this lexer family agrees on (line comment, block comment, quoted run, Postgres dollar-quoted string) starting at `source[i]`;
 *  `null` when `i` starts none of them. Never throws: an unterminated span runs to EOF with `closed: false`. */
export function scanSqlSpan(source: string, i: number, options: SqlLexOptions): SqlLexSpan | null {
  const n = source.length;
  const c = source[i];

  if (c === '-' && source[i + 1] === '-') return scanLineComment(source, i, n, 2);
  if (options.hashComments && c === '#') return scanLineComment(source, i, n, 1);
  if (c === '/' && source[i + 1] === '*') {
    return scanBlockComment(source, i, n, options.nestedBlockComments === true);
  }
  if (options.slashSlashComments && c === '/' && source[i + 1] === '/') {
    return scanLineComment(source, i, n, 2);
  }
  if (c === "'" || c === '"' || c === '`') {
    // `source[i - 1]` is the 'E'/'e' itself; `source[i - 2]` must not be an identifier character,
    // or this 'E' is the tail of a longer name, not the escape-string prefix.
    const postgresEscape =
      c === "'" &&
      options.postgresEscapeStrings === true &&
      (source[i - 1] === 'E' || source[i - 1] === 'e') &&
      !isIdentChar(source[i - 2]);
    return scanQuotedRun(source, i, n, c, postgresEscape || options.backslashEscapes);
  }
  if (options.bracketIdentifiers && c === '[') return scanBracketIdent(source, i, n);
  if (c === '$' && options.dollarQuoting && !isIdentChar(source[i - 1])) {
    return scanDollarQuote(source, i, n);
  }
  return null;
}
