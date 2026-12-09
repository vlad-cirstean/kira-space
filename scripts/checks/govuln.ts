#!/usr/bin/env bun
/**
 * Go vulnerability audit. Usage: bun run audit:go [--update]
 * `govulncheck` per Go module (root also as darwin without cgo). Needs network (vuln.go.dev).
 * Ratcheted: findings whose symbol the code can call, key `<target>:<osv>:<module>`. Imported-only
 * and required-only findings print as info (govulncheck itself exits 0 on them).
 */
import { join } from 'node:path';
import { ROOT } from '../dedup/config';
import { buildHostTool, goModuleDirs, osPasses, run } from './gotool';
import { type Metrics, runRatchet } from './ratchet';

interface Frame {
  module: string;
  package?: string;
  function?: string;
}
interface Message {
  finding?: { osv: string; fixed_version?: string; trace: Frame[] };
  osv?: { id: string; summary?: string };
}

/** Splits govulncheck's stream of concatenated pretty-printed JSON objects. */
export function splitJsonStream(text: string): unknown[] {
  const out: unknown[] = [];
  let depth = 0;
  let start = -1;
  let inString = false;
  for (let i = 0; i < text.length; i++) {
    const c = text[i];
    if (inString) {
      if (c === '\\') i++;
      else if (c === '"') inString = false;
    } else if (c === '"') inString = true;
    else if (c === '{') {
      if (depth++ === 0) start = i;
    } else if (c === '}' && --depth === 0) out.push(JSON.parse(text.slice(start, i + 1)));
  }
  return out;
}

interface Scan {
  called: Set<string>;
  imported: Set<string>;
  required: Set<string>;
  summaries: Map<string, string>;
  fixed: Map<string, string>;
}

function parseScan(out: string): Scan {
  const scan: Scan = {
    called: new Set(),
    imported: new Set(),
    required: new Set(),
    summaries: new Map(),
    fixed: new Map(),
  };
  for (const msg of splitJsonStream(out) as Message[]) {
    if (msg.osv) scan.summaries.set(msg.osv.id, msg.osv.summary ?? '');
    const f = msg.finding;
    if (!f) continue;
    const top = f.trace[0];
    const level = top.function ? 'called' : top.package ? 'imported' : 'required';
    scan[level].add(`${f.osv}:${top.module}`);
    if (f.fixed_version) scan.fixed.set(f.osv, f.fixed_version);
  }
  return scan;
}

async function measure() {
  const tool = await buildHostTool('golang.org/x/vuln/cmd/govulncheck');
  try {
    const metrics: Metrics = {};
    const summaries = new Map<string, string>();
    const fixed = new Map<string, string>();
    const info: string[] = [];
    for (const dir of goModuleDirs()) {
      for (const p of osPasses(dir)) {
        const target = dir === '.' ? `root-${p.label}` : dir;
        const tags = p.tags.length ? ['-tags', p.tags.join(',')] : [];
        const out = await run([tool.bin, ...tags, '-format', 'json', './...'], {
          cwd: join(ROOT, dir),
          env: p.env,
        });
        const scan = parseScan(out);
        for (const key of scan.called) metrics[`${target}:${key}`] = 1;
        for (const [k, v] of scan.summaries) summaries.set(k, v);
        for (const [k, v] of scan.fixed) fixed.set(k, v);
        info.push(
          `${target}: called ${scan.called.size}, imported-only ${scan.imported.size}, required-only ${scan.required.size}`,
        );
      }
    }
    return {
      metrics,
      info,
      detail: (k: string) => {
        const id = k.split(':')[1];
        return [`${summaries.get(id) ?? id}`, `fixed in ${fixed.get(id) ?? 'no fix known'}`];
      },
    };
  } finally {
    tool.cleanup();
  }
}

if (import.meta.main) {
  process.exit(
    await runRatchet({
      name: 'audit:go',
      baselinePath: join(ROOT, 'scripts', 'checks', 'baselines', 'govuln.json'),
      measure,
    }),
  );
}
