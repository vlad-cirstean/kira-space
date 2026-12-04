#!/usr/bin/env bun
/**
 * Data contract of the audit page: capabilities, candidates, families, dead code, UI groups and
 * follow-ups in one file. Usage: bun scripts/dedup/catalog.ts [--repo-url <https url>]
 * Writes testdata/catalog.json (fails above 8 MB; the inventory itself is not embedded).
 */
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { loadCandidates } from './candidates';
import { dataPath, git, langOf, ROOT, readJson, TOOL_DIR, writeJson } from './config';
import type { Phase } from './followups';
import type { LedgerEntry } from './ledger';
import type { Manifest } from './manifest';
import { finalLabel, loadRecords } from './reduce';
import {
  type Candidate,
  type InventoryRecord,
  loadVocabulary,
  type SignalRecord,
  type UiGroup,
} from './schema';

const MAX_BYTES = 8 * 1024 * 1024;

interface Canon {
  capabilities: { id: string; name: string; description: string; labels: string[] }[];
}

/** `git@host:o/r.git`, `ssh://git@host/o/r` and credentialed https URLs, as a plain https URL. */
export function normalizeRepoUrl(remote: string): string {
  let url = remote.trim();
  const scp = /^[\w.-]+@([\w.-]+):(.+)$/.exec(url);
  if (scp) url = `https://${scp[1]}/${scp[2]}`;
  url = url.replace(/^ssh:\/\/(?:[^@/]+@)?/, 'https://').replace(/^(https?:\/\/)[^@/]+@/, '$1');
  return url.replace(/\.git$/, '').replace(/\/$/, '');
}

export function fileLink(repoUrl: string, base: string, file: string, line: number, end: number) {
  return `${repoUrl}/blob/${base}/${file}#L${line}-L${end}`;
}

function readSignalFile(name: string): SignalRecord[] {
  const path = dataPath(ROOT, 'signals', `${name}.jsonl`);
  if (!existsSync(path)) return [];
  return readFileSync(path, 'utf8')
    .split('\n')
    .filter((l) => l.trim() !== '')
    .map((l) => JSON.parse(l) as SignalRecord);
}

function loadCanons(): Canon['capabilities'] {
  const dir = dataPath(ROOT, 'reduce', 'canon');
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((n) => n.endsWith('.json'))
    .sort()
    .flatMap((n) => readJson<Canon>(join(dir, n)).capabilities);
}

function optional<T>(path: string, fallback: T): T {
  return existsSync(path) ? readJson<T>(path) : fallback;
}

function capabilitySection(
  canons: Canon['capabilities'],
  candidates: readonly Candidate[],
  records: readonly InventoryRecord[],
  labelOf: (r: InventoryRecord) => string,
  wraps: Record<string, string>,
) {
  const candidateOf = new Map<string, string>();
  for (const c of candidates)
    if (c.capability && !candidateOf.has(c.capability)) candidateOf.set(c.capability, c.id);
  return canons
    .filter((cap) => candidateOf.has(cap.id))
    .map((cap) => {
      const labels = new Set(cap.labels);
      return {
        id: cap.id,
        name: cap.name,
        description: cap.description,
        labels: cap.labels,
        impls: records
          .filter((r) => labels.has(labelOf(r)) && !wraps[r.id])
          .map((r) => ({
            id: r.id,
            file: r.file,
            line: r.line,
            end: r.end,
            lines: r.lines,
            lang: langOf(r.file),
            generic: r.generic,
            behavior: r.behavior,
            edge: r.edge ?? null,
          })),
        candidate: candidateOf.get(cap.id) ?? null,
      };
    });
}

function deadSection(candidates: readonly Candidate[]) {
  const dead = candidates.filter((c) => c.type === 'dead');
  const owner = (file: string, line: number) =>
    dead.find((c) => c.members.some((m) => m.file === file && m.line <= line && m.end >= line))
      ?.id ?? null;
  return ['knip', 'deadcode'].flatMap((tool) =>
    readSignalFile(tool).map((s) => ({
      file: s.members[0].file,
      symbol: s.members[0].symbol ?? '',
      line: s.members[0].start,
      lines: s.lines,
      tool,
      testOnly: s.testOnly ?? false,
      platformRisk: s.platformRisk ?? false,
      candidate: owner(s.members[0].file, s.members[0].start),
    })),
  );
}

function familySection(candidates: readonly Candidate[]) {
  return readSignalFile('families').map((s) => ({
    id: s.group,
    impls: s.members.length,
    handRolled: s.members.filter((m) => m.handRolled).length,
    lib: s.lib ?? null,
    candidate: candidates.find((c) => c.family === s.group && c.type !== 'library')?.id ?? null,
  }));
}

function main(): number {
  const { values: o } = parseArgs({ options: { 'repo-url': { type: 'string' } } });
  const ledgerPath = dataPath(ROOT, 'ledger.json');
  if (!existsSync(ledgerPath)) {
    console.error('catalog: no ledger.json, run dup:ledger first');
    return 1;
  }
  const ledger = new Map(
    readJson<{ entries: LedgerEntry[] }>(ledgerPath).entries.map((e) => [e.candidate, e]),
  );
  const phases = optional<Phase[]>(dataPath(ROOT, 'followups.json'), []);
  const followupOf = new Map(
    phases.flatMap((p) => p.candidates.map((id) => [id, p.order] as const)),
  );
  const candidates = loadCandidates();
  const records = loadRecords();
  const vocab = loadVocabulary();
  const labelOf = (r: InventoryRecord) => finalLabel(r, vocab);
  const wraps = optional<Record<string, string>>(dataPath(ROOT, 'reduce', 'wraps.json'), {});
  const manifest = readJson<Manifest>(dataPath(ROOT, 'manifest.json'));
  const files = readJson<{ files: unknown[] }>(dataPath(ROOT, 'files.json')).files;
  const repoUrl = normalizeRepoUrl(o['repo-url'] ?? git(['remote', 'get-url', 'origin']));
  const baseline = optional<{ metrics: Record<string, number> }>(join(TOOL_DIR, 'baseline.json'), {
    metrics: {},
  });
  const capabilities = capabilitySection(loadCanons(), candidates, records, labelOf, wraps);
  const uiGroups = optional<UiGroup[]>(dataPath(ROOT, 'ui', 'groups.json'), []);
  const rawAudit = optional<{ results: { id: string; clusters: unknown[] }[] }>(
    dataPath(ROOT, 'signals', 'uiaudit.raw.json'),
    { results: [] },
  );
  const catalog = {
    meta: {
      base: manifest.base,
      repoUrl,
      generatedAt: new Date().toISOString(),
      counts: {
        files: files.length,
        slices: manifest.slices.length,
        records: records.length,
        generic: records.filter((r) => r.generic).length,
        capabilities: capabilities.length,
        candidates: candidates.length,
        exempt: candidates.filter((c) => c.exempt).length,
        adjudicated: [...ledger.values()].filter((e) => e.decision !== null).length,
      },
      ratchet: baseline.metrics,
    },
    loc: readJson<{ rows: unknown[] }>(dataPath(ROOT, 'loc.json')).rows,
    capabilities,
    candidates: candidates.map((c) => {
      const e = ledger.get(c.id);
      return {
        ...c,
        decision: e?.decision ?? null,
        reason: e?.reason ?? '',
        behaviorDiffs: e?.behaviorDiffs ?? [],
        design: e?.design ?? null,
        netLoc: e?.netLoc ?? null,
        risk: e?.risk ?? null,
        confidence: e?.confidence ?? null,
        refute: e?.refute ?? null,
        priority: e?.priority ?? 0,
        followup: followupOf.get(c.id) ?? null,
      };
    }),
    families: familySection(candidates),
    dead: deadSection(candidates),
    ui: {
      groups: uiGroups,
      audit: rawAudit.results.flatMap((r) =>
        r.clusters.map((c) => ({ channel: r.id, ...(c as object) })),
      ),
      crops: optional<string[]>(dataPath(ROOT, 'ui', 'crops.json'), []),
    },
    followups: phases,
  };
  const path = dataPath(ROOT, 'catalog.json');
  writeJson(path, catalog);
  const size = statSync(path).size;
  if (size > MAX_BYTES) {
    console.error(`catalog: ${size} bytes exceeds ${MAX_BYTES}`);
    return 1;
  }
  console.log(`catalog: ${(size / 1024).toFixed(0)} KiB, ${candidates.length} candidates`);
  return 0;
}

if (import.meta.main) process.exit(main());
