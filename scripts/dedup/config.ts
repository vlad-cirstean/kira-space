/** Shared paths, thresholds and git helpers for the duplication toolkit (`scripts/dedup/`). */
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';

export const ROOT = join(import.meta.dir, '..', '..');
export const TOOL_DIR = join(ROOT, 'scripts', 'dedup');

export type Pass = 'prod' | 'test';
export type Stream = 'A' | 'B' | 'C' | 'D';
export const STREAMS: readonly Stream[] = ['A', 'B', 'C', 'D'];

/** Slice bounds in lines: closes at `max`, or at an area change once it holds `min`. */
export const PASS_PARAMS: Record<Pass, { max: number; min: number; prefix: string }> = {
  prod: { max: 5000, min: 2500, prefix: 'S' },
  test: { max: 10000, min: 6000, prefix: 'T' },
};

/** Slices that hold calibration code (prod: path prefixes, test: path prefixes). */
export const CALIBRATION_PREFIXES: Record<Pass, readonly string[]> = {
  prod: [
    'apps/kira-space/internal/dbmcp/',
    'apps/kira-space/internal/connections/',
    'apps/kira-space/frontend/src/studio/api/',
  ],
  test: ['apps/kira-space/internal/flows/dbmcpflow/'],
};

export const MAX_BEHAVIOR_CHARS = 120;
export const MAX_VARIANT_WORDS = 3;

/** Metric inputs of the ratchet and the signal sources. */
export const JSCPD_MIN_TOKENS = 50;
export const JSCPD_MIN_LINES = 5;
export const DUPL_THRESHOLD = 100;

export function dataDir(tree: string = ROOT): string {
  return join(tree, 'scripts', 'dedup', 'testdata');
}

export function dataPath(tree: string, ...parts: string[]): string {
  return join(dataDir(tree), ...parts);
}

/** Parsed JSON, `undefined` when `text` is not JSON. */
export function tryJson(text: string): unknown {
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

export function readJson<T>(path: string): T {
  return JSON.parse(readFileSync(path, 'utf8')) as T;
}

/** Biome-style layout: two-space indent and a trailing newline. */
export function writeJson(path: string, value: unknown): void {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, `${JSON.stringify(value, null, 2)}\n`);
}

export function git(args: string[], cwd: string = ROOT): string {
  const r = spawnSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 1 << 28 });
  if (r.status !== 0) throw new Error(`git ${args.join(' ')}: ${r.stderr.trim()}`);
  return r.stdout;
}

export function gitOk(args: string[], cwd: string = ROOT): boolean {
  return spawnSync('git', args, { cwd, stdio: 'ignore' }).status === 0;
}

export function resolveRev(rev: string, cwd: string = ROOT): string {
  return git(['rev-parse', '--verify', `${rev}^{commit}`], cwd).trim();
}

export function treeFiles(base: string, cwd: string = ROOT): string[] {
  return git(['ls-tree', '-r', '-z', '--name-only', base], cwd)
    .split('\0')
    .filter(Boolean)
    .sort(byCodepoint);
}

export function byCodepoint(a: string, b: string): number {
  return a < b ? -1 : a > b ? 1 : 0;
}

/** Blob contents at `base` (null for a path that is not a blob), one `git cat-file` process. */
export function readBlobs(
  base: string,
  paths: readonly string[],
  cwd: string = ROOT,
): Map<string, Buffer | null> {
  const out = new Map<string, Buffer | null>();
  if (paths.length === 0) return out;
  const r = spawnSync('git', ['cat-file', '--batch'], {
    cwd,
    input: paths.map((p) => `${base}:${p}\n`).join(''),
    maxBuffer: 1 << 30,
  });
  if (r.status !== 0) throw new Error(`git cat-file: ${String(r.stderr)}`);
  const buf = r.stdout;
  let pos = 0;
  for (const p of paths) {
    const nl = buf.indexOf(0x0a, pos);
    const header = buf.subarray(pos, nl).toString('utf8');
    pos = nl + 1;
    const m = /^[0-9a-f]+ (\w+) (\d+)$/.exec(header);
    if (m?.[1] !== 'blob') {
      out.set(p, null);
      continue;
    }
    const size = Number(m[2]);
    out.set(p, buf.subarray(pos, pos + size));
    pos += size + 1;
  }
  return out;
}

/** Line count of text: a final unterminated line counts, a trailing newline does not. */
export function countLines(text: string): number {
  if (text === '') return 0;
  const n = text.split('\n').length;
  return text.endsWith('\n') ? n - 1 : n;
}

/** Area key of directory segments: first 4 under `apps/`, else the first 2. */
export function areaOfDir(dirParts: readonly string[]): string {
  return dirParts.slice(0, dirParts[0] === 'apps' ? 4 : 2).join('/') || '.';
}

export function areaOf(path: string): string {
  return areaOfDir(path.split('/').slice(0, -1));
}

export type Lang =
  | 'go'
  | 'ts'
  | 'vue'
  | 'sql'
  | 'shell'
  | 'lua'
  | 'yaml'
  | 'astro'
  | 'css'
  | 'html'
  | 'proto'
  | 'toml'
  | 'mod'
  | 'json'
  | 'other';

const LANG_BY_EXT: Record<string, Lang> = {
  go: 'go',
  ts: 'ts',
  mts: 'ts',
  mjs: 'ts',
  js: 'ts',
  vue: 'vue',
  sql: 'sql',
  sh: 'shell',
  lua: 'lua',
  yml: 'yaml',
  yaml: 'yaml',
  astro: 'astro',
  css: 'css',
  html: 'html',
  proto: 'proto',
  fbs: 'proto',
  toml: 'toml',
  mod: 'mod',
  json: 'json',
};

export function langOf(path: string): Lang {
  if (path.startsWith('.githooks/') && !/\.[^/]+$/.test(path)) return 'shell';
  const m = /\.([A-Za-z0-9]+)$/.exec(path);
  return (m && LANG_BY_EXT[m[1].toLowerCase()]) || 'other';
}

/** Languages CodeGraph indexes; the rest get regex or file units in the skeleton. */
export const INDEXED_LANGS: ReadonlySet<Lang> = new Set([
  'go',
  'ts',
  'vue',
  'astro',
  'yaml',
  'lua',
]);

/** Deterministic PRNG (mulberry32) seeded from any string. */
export function seededRandom(seed: string): () => number {
  let a = Number.parseInt(createHash('sha1').update(seed).digest('hex').slice(0, 8), 16);
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function shuffled<T>(items: readonly T[], rand: () => number): T[] {
  const out = [...items];
  for (let i = out.length - 1; i > 0; i--) {
    const j = Math.floor(rand() * (i + 1));
    [out[i], out[j]] = [out[j], out[i]];
  }
  return out;
}

/** Runs a command; resolves stdout. `okCodes` lists exit codes that still count as success. */
export function runCmd(
  cmd: readonly string[],
  cwd: string,
  opts: { input?: string; okCodes?: readonly number[] } = {},
): Promise<string> {
  return new Promise((resolve, reject) => {
    const child = spawn(cmd[0], cmd.slice(1), { cwd, stdio: ['pipe', 'pipe', 'pipe'] });
    const out: Buffer[] = [];
    let err = '';
    child.stdout.on('data', (d: Buffer) => out.push(d));
    child.stderr.on('data', (d) => {
      err += d;
    });
    child.on('error', reject);
    child.on('close', (code) =>
      code === 0 || (code !== null && opts.okCodes?.includes(code))
        ? resolve(Buffer.concat(out).toString('utf8'))
        : reject(new Error(`${cmd.join(' ')} exited ${code}: ${err.trim()}`)),
    );
    child.stdin.end(opts.input ?? '');
  });
}

export const PLANS_DIR = join(ROOT, 'docs', 'v0.3.30', 'plans');

/**
 * Product-concept words of this app. A symbol whose name holds one is feature-specific by default,
 * so the prefiltered map keeps it only when callers from at least two files show it is shared.
 * Seeded from the generic-rule nouns of prompts/map-prod.md and the commonest name tokens of
 * feature-specific records in the inventory.
 */
export const DOMAIN_NOUNS: ReadonlySet<string> = new Set(
  'task approval exemption connection branch agent proof board collection variable variables node tree tool mcp tab review repo query session workspace container console script secret grid column dialog menu plan request browse'.split(
    ' ',
  ),
);

/**
 * Chapter-close relabel queue: a new unit needs this many lines; a changed AI row needs the larger
 * of `minChanged` lines and `share` of the unit changed in the chapter diff.
 */
export const CLOSE_QUEUE = { minNewLines: 3, minChanged: 5, share: 0.3 };
