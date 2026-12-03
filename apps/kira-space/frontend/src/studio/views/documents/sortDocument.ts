import type { SortSpec } from '@shared/domain/queries';

// The Mongo ORDER BY box of FilterToolbar.vue: read.ts rejects a `{kind:'text'}` sort, so this parses to the structured form like a column-header click.
// Syntax is Mongo's sort document (`{ field: 1, field2: -1 }`); sortSpecToText and parseSortText must round-trip exactly.
// SORT_TERM_RE bare keys match `[A-Za-z0-9_.$]+` only; other names are quoted via JSON.stringify so re-serialisation keeps them (a name holding `"` is unsupported by the parser too).
function formatSortKey(column: string): string {
  return /^[A-Za-z0-9_.$]+$/.test(column) ? column : JSON.stringify(column);
}

export function sortSpecToText(sort: SortSpec | null): string {
  if (sort?.kind !== 'structured' || sort.terms.length === 0) return '';
  const body = sort.terms
    .map((t) => `${formatSortKey(t.column)}: ${t.direction === 'desc' ? -1 : 1}`)
    .join(', ');
  return `{ ${body} }`;
}

// Lenient like a Mongo shell sort: braces optional, keys bare or quoted, `asc`/`desc` accepted beside `1`/`-1`.
// Non `key: value` fragments are skipped; a half-typed sort is not an error.
const SORT_TERM_RE = /(?:"([^"]+)"|'([^']+)'|([A-Za-z0-9_.$]+))\s*:\s*(-?1|asc|desc)/gi;

export function parseSortText(text: string): SortSpec | null {
  const terms: { column: string; direction: 'asc' | 'desc' }[] = [];
  for (const match of text.matchAll(SORT_TERM_RE)) {
    const column = match[1] ?? match[2] ?? match[3];
    if (!column) continue;
    const value = match[4].toLowerCase();
    const direction: 'asc' | 'desc' = value === '-1' || value === 'desc' ? 'desc' : 'asc';
    terms.push({ column, direction });
  }
  return terms.length > 0 ? { kind: 'structured', terms } : null;
}
