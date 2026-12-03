export interface SqlLexOptions {
  /**
   * Whether a backslash escapes the next character in a quoted run: true for
   * MySQL/MariaDB/ClickHouse, false for Postgres/SQLite. Defaults true for unknown dialects.
   */
  backslashEscapes: boolean;
  /**
   * Whether `$$...$$`/`$tag$...$tag$` opens a dollar-quoted string; `$` is legal in MySQL/MariaDB
   * identifiers, so two would swallow the document.
   */
  dollarQuoting: boolean;
  /** MySQL, MariaDB and ClickHouse also start a line comment with `#`. */
  hashComments?: boolean;
  /** Mongo's JS-shell console starts a line comment with `//`; no SQL dialect here does. */
  slashSlashComments?: boolean;
  /** Postgres nests block comments; elsewhere the first close always ends the comment. */
  nestedBlockComments?: boolean;
  /** SQLite (and SQL Server) accept `[bracket]` identifiers; a doubled `]]` escapes `]`. */
  bracketIdentifiers?: boolean;
  /**
   * Postgres `E'...'` strings honour backslash escapes regardless of `backslashEscapes`; only for a
   * single-quoted run whose `E`/`e` is a standalone token.
   */
  postgresEscapeStrings?: boolean;
  /**
   * SQLite triggers and MySQL/MariaDB routines carry a `BEGIN ... END` body whose inner `;` do not
   * end the `CREATE`.
   */
  compoundBlocks?: boolean;
  /**
   * MySQL/MariaDB client `DELIMITER <token>` directive: the splitter consumes it and switches
   * terminator; the server never sees it.
   */
  delimiterDirective?: boolean;
}

/** Public all-optional shape callers pass; `resolveLexOptions` fills the two defaulted fields. */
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
  start: number;
  /** Exclusive end: one past the closing delimiter, or the source length when unterminated. */
  end: number;
  /** False only when the span ran to EOF without a closing delimiter; never thrown (R2). */
  closed: boolean;
  /**
   * `kind === 'quote'` only: which of `'`/`"`/`` ` `` opened it, so String and QuotedIdentifier
   * tell apart without re-reading `source[start]`.
   */
  quoteChar?: string;
}

/** `openerLen` is 1 for `#`, 2 for `--`/`//`. */
function scanLineComment(source: string, i: number, n: number, openerLen: number): SqlLexSpan {
  let j = i + openerLen;
  while (j < n && source[j] !== '\n') j++;
  return { kind: 'lineComment', start: i, end: j, closed: true };
}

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

// Postgres dollar-quoting: $$ ... $$ or $tag$ ... $tag$; `null` when `source[i]` starts none.
function scanDollarQuote(source: string, i: number, n: number): SqlLexSpan | null {
  const match = /^\$([A-Za-z_][A-Za-z0-9_]*)?\$/.exec(source.slice(i));
  if (!match) return null;
  const tag = match[0];
  const closeIdx = source.indexOf(tag, i + tag.length);
  if (closeIdx < 0) return { kind: 'dollarQuote', start: i, end: n, closed: false };
  return { kind: 'dollarQuote', start: i, end: closeIdx + tag.length, closed: true };
}

/**
 * Scans one of the four spans (line comment, block comment, quoted run, dollar-quoted string) at
 * `source[i]`; `null` when none.
 */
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
    // `source[i - 2]` must not be an identifier character, else this 'E' is the tail of a longer
    // name, not the escape-string prefix.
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
