#!/usr/bin/env bun
/**
 * Local embeddings for `dup:find`: install, vector cache and the `embedTexts` entry point.
 *   bun run dup:vectors [--no-prune]   embeds the feature map's feature and module texts
 * Everything lives in the shared cache `$KIRA_DEDUP_CACHE` (default `~/.cache/kira-dedup`):
 * `vector/` (install of scripts/dedup/vector, about 600 MB), `hf/` (model files), `vectors.sqlite`
 * (`(model, revision, sha1(text))` to float32[384]). CI never embeds.
 */
import { Database } from 'bun:sqlite';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  copyFileSync,
  existsSync,
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { parseArgs } from 'node:util';
import { ROOT, TOOL_DIR } from './config';
import { poolTexts, readMap } from './featmap';
import { scanSource, treeSource } from './featscan';

export const MODEL = 'BAAI/bge-small-en-v1.5';
export const DIM = 384;
const SRC_DIR = join(TOOL_DIR, 'vector');
const FILES = ['package.json', 'bun.lock', 'embed.mjs'];
const CHUNK = 2000;

/** Pinned model commit, read from embed.mjs so both agree. */
export const REVISION =
  /REVISION = '([0-9a-f]{40})'/.exec(readFileSync(join(SRC_DIR, 'embed.mjs'), 'utf8'))?.[1] ?? '';

export const storeRoot = (): string =>
  process.env.KIRA_DEDUP_CACHE ?? join(homedir(), '.cache', 'kira-dedup');
const installDir = () => join(storeRoot(), 'vector');

export const textHash = (text: string): string => createHash('sha1').update(text).digest('hex');

/** True when the shared install can embed (no network, no install attempt). */
export const installReady = (): boolean =>
  existsSync(join(installDir(), 'node_modules', '@huggingface', 'transformers', 'package.json'));

/** Syncs the install files into the cache; `bun install --frozen-lockfile` when they changed. */
export function syncInstall(): void {
  const dir = installDir();
  mkdirSync(dir, { recursive: true });
  let changed = !installReady();
  for (const f of FILES) {
    const from = join(SRC_DIR, f);
    const to = join(dir, f);
    if (!existsSync(to) || readFileSync(from, 'utf8') !== readFileSync(to, 'utf8')) {
      if (f !== 'embed.mjs') changed = true;
      copyFileSync(from, to);
    }
  }
  if (!changed) return;
  const r = spawnSync('bun', ['install', '--frozen-lockfile'], { cwd: dir, stdio: 'inherit' });
  if (r.status !== 0) throw new Error(`bun install in ${dir} exited ${r.status}`);
}

/** Embeds texts through the shared install: one process, model loaded once per call. */
export function embedTexts(texts: readonly string[], runtime = 'bun'): number[][] {
  if (texts.length === 0) return [];
  syncInstall();
  const tmp = mkdtempSync(join(tmpdir(), 'kira-embed-'));
  try {
    const input = join(tmp, 'in.json');
    const output = join(tmp, 'out.json');
    writeFileSync(input, JSON.stringify(texts));
    const r = spawnSync(runtime, ['embed.mjs', input, output, join(storeRoot(), 'hf')], {
      cwd: installDir(),
      encoding: 'utf8',
      maxBuffer: 1 << 28,
    });
    if (r.status !== 0)
      throw new Error(`${runtime} embed.mjs exited ${r.status}: ${r.stderr.slice(-300)}`);
    return JSON.parse(readFileSync(output, 'utf8')).vectors;
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

function openStore(): Database {
  mkdirSync(storeRoot(), { recursive: true });
  const db = new Database(join(storeRoot(), 'vectors.sqlite'));
  db.run(
    'create table if not exists v (model text, revision text, h text, vec blob, primary key (model, revision, h))',
  );
  return db;
}

const toBlob = (v: readonly number[]): Uint8Array => new Uint8Array(new Float32Array(v).buffer);
const fromBlob = (b: Uint8Array): Float32Array => new Float32Array(b.slice().buffer);

/** Stored vectors of the pinned model, by text hash. */
export function loadVectors(): Map<string, Float32Array> {
  const db = openStore();
  const rows = db
    .query('select h, vec from v where model = ? and revision = ?')
    .all(MODEL, REVISION) as {
    h: string;
    vec: Uint8Array;
  }[];
  db.close();
  return new Map(rows.map((r) => [r.h, fromBlob(r.vec)]));
}

function storeVectors(entries: readonly [string, number[]][]): void {
  const db = openStore();
  const ins = db.prepare('insert or replace into v values (?, ?, ?, ?)');
  db.transaction(() => {
    for (const [h, v] of entries) ins.run(MODEL, REVISION, h, toBlob(v));
  })();
  db.close();
}

/** Embeds the texts whose hash is not stored yet, a chunk at a time (resumable). */
export function embedMissing(texts: readonly string[], have: Map<string, Float32Array>): number {
  const todo = [...new Map(texts.map((t) => [textHash(t), t])).entries()].filter(
    ([h]) => !have.has(h),
  );
  for (let i = 0; i < todo.length; i += CHUNK) {
    const part = todo.slice(i, i + CHUNK);
    const vecs = embedTexts(part.map(([, t]) => t));
    storeVectors(part.map(([h], k) => [h, vecs[k]]));
    for (const [k, [h]] of part.entries()) have.set(h, new Float32Array(vecs[k]));
    console.error(`vectors: ${Math.min(i + CHUNK, todo.length)}/${todo.length}`);
  }
  return todo.length;
}

function prune(keep: ReadonlySet<string>): number {
  const db = openStore();
  const all = db.query('select h from v where model = ? and revision = ?').all(MODEL, REVISION) as {
    h: string;
  }[];
  const del = db.prepare('delete from v where model = ? and revision = ? and h = ?');
  let n = 0;
  db.transaction(() => {
    for (const { h } of all)
      if (!keep.has(h)) {
        del.run(MODEL, REVISION, h);
        n += 1;
      }
  })();
  db.close();
  return n;
}

function main(): number {
  const { values: o } = parseArgs({
    options: { 'no-prune': { type: 'boolean', default: false } },
  });
  const map = readMap();
  if (map.problems.length > 0) {
    console.error('vectors: feature map unreadable; run bun run dup:features --check');
    return 1;
  }
  syncInstall();
  const texts = poolTexts(map, scanSource(treeSource(ROOT)).modules).map((r) => r.text);
  const have = loadVectors();
  const added = embedMissing(texts, have);
  const keep = new Set(texts.map(textHash));
  const pruned = o['no-prune'] ? 0 : prune(keep);
  console.log(
    `vectors: ${keep.size} texts, ${added} embedded, ${pruned} pruned, cache ${storeRoot()}`,
  );
  return 0;
}

if (import.meta.main) process.exit(main());
