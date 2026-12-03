// The DDL extractor (ddl.ts) and the alias/reference walk (sqlRefs.ts) for diagnostics and hovers
// walk the same shallow token tree `@shared/domain/sqlTokens.ts` builds. `sql-tokens.ts` produces
// the same `LNode` shape from the in-house tokenizer.
import { keywordsFor } from '@shared/domain/sqlKeywords';
import { type LNode, tokenizeSql } from '@shared/domain/sqlTokens';
import { lexOptionsFor, type SqlDialect } from '../shared/sqlIdent';

export type { LNode } from '@shared/domain/sqlTokens';

export function childrenOf(node: LNode): LNode[] {
  const out: LNode[] = [];
  let c = node.firstChild;
  while (c) {
    out.push(c);
    c = c.nextSibling;
  }
  return out;
}

export function text(node: LNode, source: string): string {
  return source.slice(node.from, node.to);
}

const NAME_NODE_KINDS = new Set(['Identifier', 'QuotedIdentifier', 'Keyword']);

// A column or table named `id`/`name` tokenises as a bare Keyword under Postgres's 763-word list;
// lang-sql's sourceContext accepts Identifier/QuotedIdentifier/Keyword in a name position, and this
// extractor must too, or it drops the most common column name.
export function isNameNode(node: LNode): boolean {
  return NAME_NODE_KINDS.has(node.name);
}

/** Strips one level of identifier quoting: `"x"`, `` `x` `` (doubled quote escapes) or SQLite `[x]`
 *  (`]]` escapes). Anything else returns unchanged. */
export function unquoteIdent(raw: string): string {
  const q = raw[0];
  if ((q === '"' || q === '`') && raw.length >= 2 && raw.endsWith(q)) {
    return raw.slice(1, -1).replaceAll(q + q, q);
  }
  if (q === '[' && raw.length >= 2 && raw.endsWith(']'))
    return raw.slice(1, -1).replaceAll(']]', ']');
  return raw;
}

export function unquotedName(node: LNode, source: string): string {
  const raw = text(node, source);
  return node.name === 'QuotedIdentifier' ? unquoteIdent(raw) : raw;
}

// A CompositeIdentifier's children alternate name '.' name ...: every non-punctuation child, in
// order, is one segment.
export function splitComposite(node: LNode, source: string): string[] {
  return childrenOf(node)
    .filter(isNameNode)
    .map((n) => unquotedName(n, source));
}

export function isKeyword(node: LNode | undefined, word: string, source: string): boolean {
  return !!node && node.name === 'Keyword' && text(node, source).toLowerCase() === word;
}

export function keywordText(node: LNode | undefined, source: string): string | undefined {
  return node?.name === 'Keyword' ? text(node, source).toLowerCase() : undefined;
}

// A lookahead cursor over one statement's flat token list: every DDL shape and every SELECT
// FROM/JOIN clause is a linear scan over siblings with a few optional keywords, not a grammar.
export class TokenCursor {
  i = 0;
  constructor(
    private readonly toks: readonly LNode[],
    private readonly source: string,
  ) {}

  peek(offset = 0): LNode | undefined {
    return this.toks[this.i + offset];
  }

  atKeyword(word: string, offset = 0): boolean {
    return isKeyword(this.peek(offset), word, this.source);
  }

  eatKeyword(word: string): boolean {
    if (this.atKeyword(word)) {
      this.i++;
      return true;
    }
    return false;
  }

  next(): LNode | undefined {
    return this.toks[this.i++];
  }

  done(): boolean {
    return this.i >= this.toks.length;
  }
}

// The one place a `SqlDialect` id becomes `sql-tokens.ts`'s `SqlTokenOptions`:
// `tokenizeSql(source, tokenOptionsFor(dialect))`. Identifier quote characters per dialect
// (`@codemirror/lang-sql`'s `identifierQuotes`, restated since that library is gone): Postgres only
// `"`; MySQL/MariaDB only `` ` `` (double quote is a string there, `doubleQuotedStrings`); SQLite
// and ClickHouse accept either.
const IDENTIFIER_QUOTES: Record<SqlDialect, string> = {
  postgres: '"',
  mysql: '`',
  sqlite: '`"',
  clickhouse: '`"',
};

// Memoised per dialect so repeat calls return the same `SqlTokenOptions` reference:
// `sql-tokens.ts`'s memo compares `options` by reference, letting hover/lint/completion over one
// untouched document string share one tokenize.
const optionsCache = new Map<SqlDialect, ReturnType<typeof buildTokenOptions>>();

function buildTokenOptions(dialect: SqlDialect) {
  return {
    ...lexOptionsFor(dialect),
    keywords: keywordsFor(dialect),
    identifierQuotes: IDENTIFIER_QUOTES[dialect],
  };
}

export function tokenOptionsFor(dialect: SqlDialect): ReturnType<typeof buildTokenOptions> {
  let cached = optionsCache.get(dialect);
  if (!cached) {
    cached = buildTokenOptions(dialect);
    optionsCache.set(dialect, cached);
  }
  return cached;
}

/** `tokenizeSql(source, tokenOptionsFor(dialect))`, named for what every former
 *  `dialect.language.parser.parse(source).topNode` call site now reads instead. */
export function parseSql(dialect: SqlDialect, source: string): LNode {
  return tokenizeSql(source, tokenOptionsFor(dialect));
}
