/** Paths, unit registry and prompt rendering shared by the map-value harness. */
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { dataPath, ROOT, readJson, STREAMS, TOOL_DIR, writeJson } from './config';

export const WORKTREES = resolve(ROOT, '..');
export const BASE_TREE = join(WORKTREES, 'base');
export const HISTORY = join(WORKTREES, 'p808-history.git');
export const CASES = join(WORKTREES, 'p808-cases');
/** Prompts, agent outputs outside the repo, indexes: never committed. */
export const RUNS = process.env.P808_RUNS ?? join(WORKTREES, 'p808-runs');
export const BASE_SHA = '4eb229a96';

export const p808 = (...parts: string[]): string => dataPath(ROOT, 'p808', ...parts);
/** Repo-relative path of a data file, as `units.json` stores it. */
export const rel = (...parts: string[]): string => `scripts/dedup/testdata/p808/${parts.join('/')}`;

export interface P808Unit {
  unit: string;
  exp: string;
  stream: string;
  paths: string[];
  steps: string[];
  /** Prompt file the orchestrator hands the agent (rendered by `p808prompt.ts`). */
  model?: string;
}

export const UNITS = p808('units.json');

export function readUnits(): P808Unit[] {
  return existsSync(UNITS) ? readJson<P808Unit[]>(UNITS) : [];
}

/** Replaces every unit of `exp` (idempotent plan), keeping other experiments' units. */
export function setUnits(exp: string, units: Omit<P808Unit, 'exp' | 'stream' | 'steps'>[]): void {
  const next = units.map((u, i) => ({
    ...u,
    exp,
    stream: STREAMS[i % STREAMS.length],
    steps: u.paths.map(() => exp),
  }));
  writeJson(UNITS, [...readUnits().filter((u) => u.exp !== exp), ...next]);
}

/** Adds or replaces units by id, leaving every other unit (rewrite and extra units of an exp). */
export function upsertUnits(
  exp: string,
  units: (Omit<P808Unit, 'exp' | 'stream' | 'steps'> & { step?: string; stream?: string })[],
): void {
  const all = readUnits();
  const mine = all.filter((u) => u.exp === exp);
  for (const u of units) {
    const at = mine.findIndex((m) => m.unit === u.unit);
    const { step, stream, ...rest } = u;
    const row = {
      ...rest,
      exp,
      stream: stream ?? STREAMS[(at < 0 ? mine.length : at) % STREAMS.length],
      steps: u.paths.map(() => step ?? exp),
    };
    if (at < 0) mine.push(row);
    else mine[at] = row;
  }
  writeJson(UNITS, [...all.filter((u) => u.exp !== exp), ...mine]);
}

export function readJsonl<T>(path: string): T[] {
  return readFileSync(path, 'utf8')
    .split('\n')
    .filter((l) => l.trim())
    .map((l) => JSON.parse(l) as T);
}

export function writeText(path: string, text: string): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

/** Replaces `{{key}}`; a missing key throws so a prompt never ships a hole. */
export function render(template: string, vars: Record<string, string>): string {
  return template.replace(/\{\{(\w+)\}\}/g, (_, k: string) => {
    if (!(k in vars)) throw new Error(`prompt template: no value for {{${k}}}`);
    return vars[k];
  });
}

export const promptTemplate = (name: string): string =>
  readFileSync(join(TOOL_DIR, 'prompts', name), 'utf8');

/** Leak audit patterns per experiment (`usage.ts --audit-exp`). */
export const FORBIDDEN: Record<string, string[]> = {
  d: ['testdata/(inventory|calibration|reduce|ledger|candidates)', 'plans/P807'],
  f: [
    'testdata/(verdicts|ledger|candidates|gate)',
    'plans/P807',
    'scripts/dedup/(testdata/)?\\S*catalog',
    'testdata/catalog',
    'dup:catalog',
  ],
  b: ['testdata/(inventory|calibration)'],
  a: [
    '(?<!`)/home/user/kira-space/(?!\\.claude/worktrees/(p808-|v0330/scripts/dedup/find\\.ts))',
    'testdata/(inventory|skeleton|calibration|reduce|signals|verdicts|ledger|candidates|gate|catalog|p808)',
    'P807',
    'ledger',
  ],
  case: ['testdata/(?![`]|p808/a/authored)', 'P807', 'ledger'],
  e: [],
};
FORBIDDEN.judge = FORBIDDEN.a
  .map((p) =>
    p.startsWith('testdata/(inventory')
      ? 'testdata/(inventory|skeleton|calibration|reduce|signals|verdicts|ledger|candidates|gate|catalog|p808/(?!a/judge))'
      : p.startsWith('(?<!`)/home')
        ? '(?<!`)/home/user/kira-space/(?!\\.claude/worktrees/(p808-|v0330/scripts/dedup/(find\\.ts|testdata/p808/a/judge)|(?![\\w.])))'
        : p,
  )
  .concat(['p808-runs/(?!judge\\b|prompts/a_judge)', 'a_[AN]\\d+_(base|map)']);

/** Substring every `codegraph_explore` projectPath must carry, per experiment. */
export const REQUIRE_PROJECT: Record<string, string> = {
  d: 'worktrees/base',
  f: 'worktrees/base',
  b: 'worktrees/base',
  a: 'p808-case-',
  case: 'worktrees/base',
  judge: 'p808-case-',
};
