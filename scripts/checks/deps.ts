#!/usr/bin/env bun
/**
 * TS dependency boundaries and import cycles. Usage: bun run lint:deps | lint:cycles [--update]
 * dependency-cruiser `cruise()` once per tsconfig (aliases differ per project), rules from
 * `.dependency-cruiser.json`. `boundaries` mode checks every rule but `no-circular`; `cycles` mode
 * checks only `no-circular`. Both are lower-only ratchets: a new violation fails, `--update`
 * lowers.
 */
import { join } from 'node:path';
import { cruise, type IViolation } from 'dependency-cruiser';
import extractTSConfig from 'dependency-cruiser/config-utl/extract-ts-config';
import { ROOT, readJson } from '../dedup/config';
import { type Metrics, runRatchet } from './ratchet';

type Mode = 'boundaries' | 'cycles';
type Rule = { name: string } & Record<string, unknown>;
interface Config {
  forbidden: Rule[];
  options: Record<string, unknown>;
}

const FE = 'apps/kira-space/frontend';
/** One cruise per tsconfig. `cyclesOnly` projects hold no boundary-ruled code. */
const PROJECTS: { tsConfig: string; roots: string[]; cyclesOnly?: boolean }[] = [
  { tsConfig: `${FE}/tsconfig.json`, roots: [`${FE}/src`, 'packages'] },
  { tsConfig: `${FE}/tsconfig.mobile.json`, roots: [`${FE}/mobile`] },
  { tsConfig: 'site/tsconfig.json', roots: ['site/src', 'site/scripts'] },
  {
    tsConfig: 'apps/kira-space/tsconfig.tests.json',
    roots: ['apps/kira-space/tests', 'scripts'],
    cyclesOnly: true,
  },
];

/** Cycle as module list rotated to its smallest member, joined `>`: stable across edits. */
export function cycleKey(modules: string[]): string {
  const start = modules.indexOf([...modules].sort()[0]);
  return [...modules.slice(start), ...modules.slice(0, start)].join('>');
}

function keyOf(v: IViolation): string {
  if (v.rule.name === 'no-circular') return cycleKey((v.cycle ?? []).map((c) => c.name));
  return `${v.rule.name}:${v.from}->${v.to}`;
}

async function measure(mode: Mode) {
  const config = readJson<Config>(join(ROOT, '.dependency-cruiser.json'));
  const forbidden = config.forbidden.filter(
    (r) => (r.name === 'no-circular') === (mode === 'cycles'),
  );
  const metrics: Metrics = {};
  const detail = new Map<string, string>();
  for (const p of PROJECTS) {
    if (p.cyclesOnly && mode !== 'cycles') continue;
    const options = {
      ...config.options,
      ruleSet: { forbidden },
      validate: true,
      tsConfig: { fileName: join(ROOT, p.tsConfig) },
      baseDir: ROOT,
    };
    const res = await cruise(p.roots, options as never, undefined, {
      tsConfig: extractTSConfig(join(ROOT, p.tsConfig)).options,
    });
    const out = res.output;
    if (typeof out === 'string') throw new Error('dependency-cruiser returned text output');
    for (const v of out.summary.violations) {
      const key = keyOf(v);
      metrics[key] = 1;
      if (!detail.has(key)) detail.set(key, v.rule.name);
    }
  }
  const comments = new Map(config.forbidden.map((r) => [r.name, String(r.comment ?? '')]));
  return {
    metrics,
    detail: (k: string) => {
      const rule = detail.get(k) ?? '';
      return [`${rule}: ${comments.get(rule) ?? ''}`];
    },
  };
}

if (import.meta.main) {
  const mode = process.argv[2] as Mode;
  if (mode !== 'boundaries' && mode !== 'cycles') {
    console.error('usage: deps.ts <boundaries|cycles> [--update]');
    process.exit(2);
  }
  process.exit(
    await runRatchet({
      name: mode === 'cycles' ? 'lint:cycles' : 'lint:deps',
      baselinePath: join(
        ROOT,
        'scripts',
        'checks',
        'baselines',
        mode === 'cycles' ? 'cycles.json' : 'deps.json',
      ),
      measure: () => measure(mode),
    }),
  );
}
