#!/usr/bin/env bun
/**
 * Groups the records of a UI inventory run (env KIRA_UI_INVENTORY, see docs/DEV_ENVIRONMENT.md).
 *   bun scripts/dedup/ui.ts --dir <inventory dir>
 * Writes testdata/ui/groups.json (by role, slot and tag, then by computed-style signature) and
 * testdata/ui/crops.json (signatures that have a crop image in the directory).
 */
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, relative, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, ROOT, writeJson } from './config';
import type { UiGroup } from './schema';

interface RawRecord {
  role: string | null;
  slot: string | null;
  tag: string;
  component: string | null;
  sig: string;
  count: number;
  spec: string;
}

const bySort = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

export function groupRecords(records: readonly RawRecord[]): UiGroup[] {
  const groups = new Map<string, UiGroup>();
  const detail = new Map<string, { components: Set<string>; specs: Set<string> }>();
  for (const r of records) {
    const key = `${r.role ?? ''}|${r.slot ?? ''}|${r.tag}`;
    let g = groups.get(key);
    if (!g) {
      const id = `U-${createHash('sha1').update(key).digest('hex').slice(0, 8)}`;
      g = { id, role: r.role, slot: r.slot, tag: r.tag, sigs: [], variants: 0 };
      groups.set(key, g);
    }
    let sig = g.sigs.find((s) => s.sig === r.sig);
    if (!sig) {
      sig = { sig: r.sig, count: 0, components: [], specs: [], shadcn: r.slot !== null };
      g.sigs.push(sig);
    }
    sig.count += r.count;
    const d = detail.get(`${key}|${r.sig}`) ?? { components: new Set(), specs: new Set() };
    if (r.component) d.components.add(r.component);
    d.specs.add(relative(ROOT, r.spec));
    detail.set(`${key}|${r.sig}`, d);
  }
  for (const [key, g] of groups) {
    for (const s of g.sigs) {
      const d = detail.get(`${key}|${s.sig}`);
      s.components = [...(d?.components ?? [])].sort(bySort);
      s.specs = [...(d?.specs ?? [])].sort(bySort);
    }
    g.sigs.sort((a, b) => b.count - a.count || bySort(a.sig, b.sig));
    g.variants = g.sigs.length;
  }
  return [...groups.values()].sort((a, b) => bySort(a.id, b.id));
}

function main(): number {
  const { values: o } = parseArgs({ options: { dir: { type: 'string' } } });
  if (!o.dir || !existsSync(o.dir)) {
    console.error('ui: pass --dir <inventory dir> (a KIRA_UI_INVENTORY run)');
    return 2;
  }
  const dir = resolve(o.dir);
  const records = readdirSync(dir)
    .filter((n) => n.endsWith('.json'))
    .sort()
    .flatMap((n) => JSON.parse(readFileSync(join(dir, n), 'utf8')) as RawRecord[]);
  if (records.length === 0) {
    console.error(`ui: no records in ${dir}`);
    return 1;
  }
  const groups = groupRecords(records);
  const cropDir = join(dir, 'crops');
  const crops = existsSync(cropDir)
    ? readdirSync(cropDir)
        .filter((n) => n.endsWith('.webp'))
        .map((n) => n.slice(0, -5))
        .sort()
    : [];
  writeJson(dataPath(ROOT, 'ui', 'groups.json'), groups);
  writeJson(dataPath(ROOT, 'ui', 'crops.json'), crops);
  console.log(`ui: ${records.length} records, ${groups.length} groups, ${crops.length} crops`);
  return 0;
}

if (import.meta.main) process.exit(main());
