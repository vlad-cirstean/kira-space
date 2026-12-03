// ddl.ts and sqlRefs.ts walk the shallow token tree from `@shared/domain/sqlTokens.ts`; `sql-tokens.ts` yields the same `LNode` shape.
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

// A column named `id`/`name` tokenises as a Keyword under Postgres's 763-word list; name positions must accept Identifier, QuotedIdentifier and Keyword.
export function isNameNode(node: LNode): boolean {
  return NAME_NODE_KINDS.has(node.name);
}

/** Strips one level of identifier quoting: `"x"`, `` `x` `` (doubled quote escapes) or SQLite `[x]` (`]]` escapes); anything else is unchanged. */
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

// A CompositeIdentifier's children alternate name, '.', name: each non-punctuation child is one segment.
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

// Lookahead cursor over one statement's flat tokens: DDL shapes and FROM/JOIN clauses are linear scans with optional keywords, not a grammar.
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

// The one place a `SqlDialect` becomes `SqlTokenOptions`. Quotes: Postgres `"` only; MySQL/MariaDB backtick only (double quote is a string); SQLite and ClickHouse either.
const IDENTIFIER_QUOTES: Record<SqlDialect, string> = {
  postgres: '"',
  mysql: '`',
  sqlite: '`"',
  clickhouse: '`"',
};

// Memoised per dialect: the `sql-tokens.ts` memo compares `options` by reference, so hover, lint and completion share one tokenize.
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

/** `tokenizeSql(source, tokenOptionsFor(dialect))`. */
export function parseSql(dialect: SqlDialect, source: string): LNode {
  return tokenizeSql(source, tokenOptionsFor(dialect));
}
