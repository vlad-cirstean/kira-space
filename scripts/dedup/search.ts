/** Search helpers shared by `dup:find` and the retrieval harness. */
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT } from './config';
import { FAMILIES } from './families';
import { conventionRules, uiRules } from './primitives';
import { splitWords } from './words';

/** Reciprocal rank fusion, k = 60. */
export function fuse(lists: readonly (readonly string[])[]): string[] {
  const score = new Map<string, number>();
  for (const l of lists)
    for (const [i, k] of l.entries()) score.set(k, (score.get(k) ?? 0) + 1 / (60 + i + 1));
  return [...score].sort(([a, x], [b, y]) => y - x || (a < b ? -1 : 1)).map(([k]) => k);
}

/** One token without spaces is an identifier: FTS only. */
export const isIdentifier = (text: string): boolean => !/\s/.test(text.trim());

export interface Guard {
  id: string;
  text: string;
}

/** Guards, conventions and library families whose text holds a query word. */
export function guardsFor(words: readonly string[]): Guard[] {
  const read = (p: string) =>
    existsSync(join(ROOT, p)) ? readFileSync(join(ROOT, p), 'utf8') : '';
  const wanted = words.filter((w) => w.length >= 3);
  const hit = (text: string) => {
    const have = new Set(splitWords(text));
    return wanted.some((w) => have.has(w));
  };
  const out: Guard[] = [];
  for (const r of uiRules(read('scripts/check-ui-primitives.sh')))
    if (hit(r.message)) out.push({ id: r.id, text: r.message });
  for (const r of conventionRules(read('scripts/check-conventions.ts')))
    if (hit(r.text)) out.push({ id: r.id, text: r.text });
  for (const f of FAMILIES) {
    if (!hit(f.id)) continue;
    const libs = [f.lib?.ts && `ts ${f.lib.ts.source}`, f.lib?.go && `go ${f.lib.go.source}`];
    out.push({
      id: `family ${f.id}`,
      text: `use ${libs.filter(Boolean).join(', ') || 'the shared helper'}`,
    });
  }
  return out.slice(0, 6);
}

export const dot = (a: Float32Array, b: Float32Array) => {
  let s = 0;
  for (let i = 0; i < a.length; i++) s += a[i] * b[i];
  return s;
};
