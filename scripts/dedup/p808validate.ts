/** Output validators for map-value experiment units (stage P of status.ts). */
import { readFileSync } from 'node:fs';
import { DECISIONS } from './schema';

export const ACTIONABLE: ReadonlySet<string> = new Set([
  'merge',
  'merge-partial',
  'delete',
  'use-library',
]);

const REQUIRED: Record<string, readonly string[]> = {
  d: ['target', 'plain', 'ident'],
  f: ['candidate', 'decision', 'actionable', 'reason', 'evidence'],
  frefute: ['candidate', 'holds', 'why'],
  b: ['id', 'label'],
  e: ['key', 'label'],
  case: ['case', 'focus'],
  judge: ['entry', 'fit', 'why'],
  arun: ['case', 'arm', 'reuse', 'new', 'usage'],
};

/** Row-level rules beyond presence of fields; a message per broken rule. */
const RULES: Record<string, (r: Record<string, unknown>) => string | null> = {
  f: (r) =>
    !DECISIONS.includes(r.decision as never)
      ? `decision must be one of ${DECISIONS.join(', ')}`
      : r.actionable !== ACTIONABLE.has(String(r.decision))
        ? 'actionable must be true exactly for merge, merge-partial, delete, use-library'
        : null,
  frefute: (r) =>
    ['X', 'Y', 'neither'].includes(String(r.holds)) ? null : 'holds must be X, Y or neither',
  judge: (r) => (['fit', 'unfit'].includes(String(r.fit)) ? null : 'fit must be fit or unfit'),
  d: (r) =>
    typeof r.plain === 'string' && typeof r.ident === 'string' && r.plain && r.ident
      ? null
      : 'plain and ident must be non-empty strings',
};

const parseRows = (text: string, lines: boolean): Record<string, unknown>[] =>
  lines
    ? text
        .split('\n')
        .filter((l) => l.trim())
        .map((l) => JSON.parse(l))
    : [JSON.parse(text)].flat();

const KEYS = ['candidate', 'id', 'target', 'key', 'case', 'entry'] as const;
export const rowKey = (r: Record<string, unknown>): string =>
  String(KEYS.map((k) => r?.[k]).find((v) => v !== undefined));

/** Problems of one unit output file; `kind` selects the required fields. */
export function checkUnitFile(kind: string, path: string, ids: readonly string[] = []): string[] {
  let text: string;
  try {
    text = readFileSync(path, 'utf8');
  } catch {
    return ['file missing'];
  }
  let rows: Record<string, unknown>[];
  try {
    rows = parseRows(text, path.endsWith('.jsonl'));
  } catch {
    return ['not valid JSON'];
  }
  if (rows.length === 0) return ['empty'];
  const need = REQUIRED[kind] ?? [];
  const out = rows.flatMap((r, i) => {
    const missing = need.filter((k) => r?.[k] === undefined).map((k) => `row ${i}: missing ${k}`);
    const broken = missing.length === 0 ? RULES[kind]?.(r) : null;
    return broken ? [...missing, `row ${i}: ${broken}`] : missing;
  });
  const have = new Set(rows.map(rowKey));
  for (const id of ids) if (!have.has(id)) out.push(`no row for ${id}`);
  return out;
}
