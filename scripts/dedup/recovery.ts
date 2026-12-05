/** Downstream recovery of confirmed clusters from inventory records (b, metric D). */
import { readdirSync } from 'node:fs';
import { capabilityKind, loadCandidates } from './candidates';
import { dataPath, ROOT, readJson } from './config';
import { isGateCluster } from './gate';
import type { LedgerEntry } from './ledger';
import { finalLabel } from './reduce';
import type { CandidateMember, InventoryRecord, Vocabulary } from './schema';

type Rec = Pick<InventoryRecord, 'id' | 'file' | 'line' | 'generic' | 'label'> &
  Partial<InventoryRecord>;

/** Canon label to K-id over every family file. */
export function canonLabels(tree: string = ROOT): Map<string, string> {
  const dir = dataPath(tree, 'reduce', 'canon');
  const out = new Map<string, string>();
  for (const name of readdirSync(dir).filter((n) => n.endsWith('.json'))) {
    const canon = readJson<{ capabilities: { id: string; labels: string[] }[] }>(`${dir}/${name}`);
    for (const c of canon.capabilities) for (const l of c.labels) out.set(l, c.id);
  }
  return out;
}

export interface ClusterRef {
  id: string;
  members: { id: string; file: string }[];
}

/** Confirmed clusters (gate rule) with their member ids and files. */
export function sureClusters(tree: string = ROOT): ClusterRef[] {
  const entries = readJson<{ entries: LedgerEntry[] }>(dataPath(tree, 'ledger.json')).entries;
  const byId = new Map(loadCandidates(tree).map((c) => [c.id, c]));
  return entries
    .filter(isGateCluster)
    .map((e) => ({ id: e.candidate, members: byId.get(e.candidate)?.members ?? [] }));
}

/**
 * A cluster is recovered when 2+ members in distinct files share a canon K-id or an exact
 * verb.object, and the capability rule accepts them. Members without a record never count.
 */
export function recovered(
  members: readonly { id: string }[],
  records: ReadonlyMap<string, Rec>,
  vocab: Vocabulary,
  canon: ReadonlyMap<string, string>,
): boolean {
  const groups = new Map<string, CandidateMember[]>();
  for (const m of members) {
    const r = records.get(m.id);
    if (!r) continue;
    const label = finalLabel(r as InventoryRecord, vocab);
    const cm = {
      id: r.id,
      file: r.file,
      line: r.line,
      end: r.line,
      lines: 1,
      generic: r.generic,
      label,
    };
    const keys = [`vo:${label.split('.').slice(0, 2).join('.')}`];
    const k = canon.get(label);
    if (k) keys.push(`k:${k}`);
    for (const key of keys) groups.set(key, [...(groups.get(key) ?? []), cm]);
  }
  return [...groups.values()].some((g) => capabilityKind(g) !== null);
}
