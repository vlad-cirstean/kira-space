/** Output validators for map-value experiment units (stage P of status.ts). */
import { readFileSync } from 'node:fs';

const REQUIRED: Record<string, readonly string[]> = {
  d: ['target', 'plain', 'ident'],
  f: ['candidate', 'decision', 'actionable', 'reason', 'evidence'],
  frefute: ['candidate', 'holds', 'why'],
  b: ['id', 'label'],
  e: ['key', 'label'],
};

const parseRows = (text: string, lines: boolean): Record<string, unknown>[] =>
  lines
    ? text
        .split('\n')
        .filter((l) => l.trim())
        .map((l) => JSON.parse(l))
    : [JSON.parse(text)].flat();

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
  const out = rows.flatMap((r, i) =>
    need.filter((k) => r?.[k] === undefined).map((k) => `row ${i}: missing ${k}`),
  );
  const have = new Set(rows.map((r) => String(r?.candidate ?? r?.id ?? r?.target ?? r?.key)));
  for (const id of ids) if (!have.has(id)) out.push(`no row for ${id}`);
  return out;
}
