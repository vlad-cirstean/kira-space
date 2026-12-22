// Lays out two datasets with the web graph's own code and writes them for the GPUI example:
// `repo` (this repository's commits, extended with synthetic branches and merges to 50,000 rows)
// and `busy` (12 lanes occupied in every row). Each gets `<name>.bin` for the example and
// `<name>.json` (lane, colour, node kind, head, segment count per row) for the spec.
// Usage: bun dump.ts [out dir] [--web-svg <file>]  (the SVG is the web graph's first 40 rows)

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { layoutAppend } from '../../../../../packages/git-core/src/graph/layout.ts';
import type { CommitRecord, DecorationRef } from '../../../../../packages/git-core/src/index.ts';
import { CommitStore } from '../../../../../packages/git-core/src/store/commitStore.ts';
import { GEOMETRY, graphColumnWidth } from '../../../../../packages/git-ui/src/graph/geometry.ts';
import {
  type EdgeSegment,
  LayoutStore,
} from '../../../../../packages/git-ui/src/graph/layoutStore.ts';
import { nodeKindFor } from '../../../../../packages/git-ui/src/graph/palette.ts';
import {
  edgeCommand,
  isHeadDecoration,
  isStashRow,
  planNode,
} from '../../../../../packages/git-ui/src/graph/rowSvg.ts';

const ROWS = 50_000;
const BUSY_LANES = 12;
const ROW_HEIGHT = 28;
const KINDS = ['commit', 'merge', 'stash'] as const;
const REPO = `${import.meta.dir}/../../../../..`;

interface Commit {
  parents: number[];
  subject: string;
  author: string;
  time: number;
  decoration: DecorationRef[];
}

const repoCommits = (): Commit[] => {
  const out = execFileSync(
    'git',
    ['log', '--date-order', '--format=%x01%H%x00%P%x00%an%x00%at%x00%D%x00%s', 'HEAD'],
    { cwd: REPO, encoding: 'utf8', maxBuffer: 1 << 28 },
  );
  const records = out
    .split('\x01')
    .filter(Boolean)
    .map((r) => r.replace(/\n$/, '').split('\x00'));
  const rowOf = new Map(records.map((r, i) => [r[0] as string, i]));
  return records.map(([, parents = '', author = '', time = '0', refs = '', subject = '']) => ({
    parents: parents
      .split(' ')
      .map((p) => rowOf.get(p))
      .filter((p): p is number => p !== undefined),
    subject,
    author,
    time: Number(time),
    decoration: refs.startsWith('HEAD') ? [{ kind: 'head' }] : [],
  }));
};

// Deterministic, so two runs lay out the same graph.
const random = (seed: number) => () => {
  seed = (seed * 48271) % 2147483647;
  return seed / 2147483647;
};

// Which branch each synthetic row is on: branches open and close at random, 0 is the main line.
const schedule = (count: number, next: () => number): number[] => {
  const active = [0];
  let serial = 1;
  return Array.from({ length: count }, () => {
    if (active.length < 7 && next() < 0.08) active.push(serial++);
    else if (active.length > 1 && next() < 0.07) {
      active.splice(1 + Math.floor(next() * (active.length - 1)), 1);
    }
    const pick = next() < 0.45 ? 0 : Math.floor(next() * active.length);
    return active[pick] as number;
  });
};

// Each row's first parent is the next older row of its branch, or the main line where the branch
// forked. Each branch's newest row is merged by the nearest newer main row.
const link = (out: Commit[], start: number, branch: number[]): void => {
  const older = new Map<number, number>();
  let main: number | undefined;
  for (let row = out.length - 1; row >= start; row--) {
    const id = branch[row - start] as number;
    const parent = older.get(id) ?? main;
    if (parent !== undefined) (out[row] as Commit).parents.push(parent);
    older.set(id, row);
    if (id === 0) main = row;
  }
  const tips = new Set<number>();
  let into: number | undefined;
  for (let row = start; row < out.length; row++) {
    const id = branch[row - start] as number;
    if (id === 0) into = row;
    else if (!tips.has(id)) {
      tips.add(id);
      if (into !== undefined) (out[into] as Commit).parents.push(row);
    }
  }
};

// Appends rows below `commits` until there are `ROWS`, so the graph has forks, merges and, through
// quiet branches, edges far longer than a screen.
const extend = (commits: Commit[]): Commit[] => {
  const start = commits.length;
  const next = random(7);
  const out = [...commits];
  for (let row = start; row < ROWS; row++) {
    const source = commits[row % start] as Commit;
    out.push({ ...source, parents: [], decoration: [], time: source.time - row * 60 });
  }
  // The last repository commit (a shallow or root commit) continues into the synthetic rows.
  (out[start - 1] as Commit).parents = [start];
  link(out, start, schedule(ROWS - start, next));
  for (let row = start + 500; row + 700 < ROWS; row += 500) {
    const target = row + 100 + Math.floor(next() * 600);
    const commit = out[row] as Commit;
    if (!commit.parents.includes(target)) commit.parents.push(target);
  }
  for (let row = start + 997; row < ROWS; row += 997) {
    (out[row] as Commit).decoration = [{ kind: 'stash', index: 0 }];
  }
  return out;
};

const widen = (source: Commit[]): Commit[] =>
  Array.from({ length: ROWS }, (_, row) => ({
    ...(source[row % source.length] as Commit),
    parents: row + BUSY_LANES < ROWS ? [row + BUSY_LANES] : [],
    decoration: [],
  }));

// Looks like a real sha: the store's sha table hashes on it.
const sha = (row: number) => createHash('sha1').update(String(row)).digest('hex');

const layout = (commits: Commit[]) => {
  const store = new CommitStore();
  const shas = commits.map((_, row) => sha(row));
  const records = commits.map((c, row): CommitRecord => {
    const identity = { name: c.author, email: '', timestamp: c.time };
    return {
      sha: shas[row] as string,
      parents: c.parents.map((p) => shas[p] as string),
      author: identity,
      committer: identity,
      subject: c.subject,
      decoration: c.decoration,
    };
  });
  store.appendPage(records);
  const { chunk } = layoutAppend(store.layoutInput(0, store.rowCount));
  const graph = new LayoutStore();
  graph.append(chunk);
  const segments: EdgeSegment[] = [];
  const rows = commits.map((c, row) => ({
    lane: graph.laneOf(row),
    color: graph.colorOf(row),
    kind: nodeKindFor(c.parents.length, isStashRow(c.decoration)),
    head: c.decoration.some(isHeadDecoration),
    segments: graph.segmentsInRow(row, segments),
  }));
  return { chunk, graph, rows };
};

const date = (time: number) => new Date(time * 1000).toISOString().slice(0, 16).replace('T', ' ');

// `KGR1`, rows, lanes, edge count; the chunk's edge words; then per row lane, colour, kind, head
// and three length-prefixed strings. All little-endian.
const encode = (commits: Commit[], { chunk, graph, rows }: ReturnType<typeof layout>): Buffer => {
  const parts: Buffer[] = [];
  const u32 = (...values: number[]) => {
    const b = Buffer.alloc(values.length * 4);
    values.forEach((v, i) => {
      b.writeUInt32LE(v >>> 0, i * 4);
    });
    parts.push(b);
  };
  const text = (value: string) => {
    const bytes = Buffer.from(value.slice(0, 200), 'utf8');
    u32(bytes.length);
    parts.push(bytes);
  };
  parts.push(Buffer.from('KGR1'));
  u32(rows.length, graph.laneCount, chunk.edges.length / 6);
  parts.push(Buffer.from(chunk.edges.buffer, chunk.edges.byteOffset, chunk.edges.byteLength));
  rows.forEach((row, i) => {
    const c = commits[i] as Commit;
    u32(row.lane, row.color, KINDS.indexOf(row.kind as (typeof KINDS)[number]), row.head ? 1 : 0);
    text(c.subject);
    text(c.author);
    text(date(c.time));
  });
  return Buffer.concat(parts);
};

// The web graph's own planning half, drawn as one SVG: what `buildRowSvg` puts in each row.
const webSvg = (commits: Commit[], { graph, rows }: ReturnType<typeof layout>): string => {
  const css = readFileSync(`${REPO}/packages/theme/src/tokens.css`, 'utf8');
  const token = (name: string): string => {
    const value = new RegExp(`--kira-${name}:\\s*([^;]+);`).exec(css)?.[1]?.trim() ?? '';
    const alias = /^var\(--kira-(.+)\)$/.exec(value)?.[1];
    return alias ? token(alias) : value;
  };
  const lane = (color: number) => token(`lane-${color % 8}`);
  const width = 1024;
  const graphWidth = graphColumnWidth(graph.laneCount);
  const out: string[] = [];
  const xml = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;');
  const segments: EdgeSegment[] = [];
  for (let row = 0; row < 40; row++) {
    const c = commits[row] as Commit;
    const info = rows[row] as (typeof rows)[number];
    const count = graph.segmentsInRow(row, segments);
    const slice = {
      row,
      lane: info.lane,
      color: info.color,
      laneCount: graph.laneCount,
      nodeKind: info.kind,
      segments,
      segmentCount: count,
      isHead: info.head,
    };
    const nodes = planNode(slice, ROW_HEIGHT / 2);
    const shape = (n: (typeof nodes)[number]) => {
      if (n.isHeadHalo) return `fill="${token('info')}" fill-opacity="0.15"`;
      if (n.isHeadRing)
        return `fill="none" stroke="${token('info')}" stroke-width="${GEOMETRY.headRingStrokeWidth}"`;
      if (n.filled) return `fill="${lane(n.color)}" stroke="${lane(n.color)}"`;
      const dash = n.dashed
        ? ` stroke-dasharray="${GEOMETRY.strokeWidth} ${GEOMETRY.strokeWidth}"`
        : '';
      return `fill="none" stroke="${lane(n.color)}" stroke-width="${GEOMETRY.strokeWidth}"${dash}`;
    };
    const circle = (n: (typeof nodes)[number]) =>
      `<circle cx="${n.cx}" cy="${n.cy}" r="${n.r}" ${shape(n)}/>`;
    out.push(`<g transform="translate(0 ${row * ROW_HEIGHT})">`);
    out.push(...nodes.filter((n) => n.isHeadHalo).map(circle));
    for (let i = 0; i < count; i++) {
      const segment = segments[i] as EdgeSegment;
      out.push(
        `<path d="${edgeCommand(segment, row, ROW_HEIGHT, ROW_HEIGHT / 2)}" fill="none" stroke="${lane(segment.color)}" stroke-width="${GEOMETRY.strokeWidth}"/>`,
      );
    }
    out.push(...nodes.filter((n) => !n.isHeadHalo).map(circle));
    const text = (x: number, value: string, color: string) =>
      `<text x="${x}" y="${ROW_HEIGHT / 2 + 4}" font-family="Inter" font-size="${token('t-md').replace('px', '') || 12}" fill="${color}">${xml(value)}</text>`;
    out.push(text(graphWidth, c.subject.slice(0, 90), token('fg')));
    out.push(text(width - 290, c.author, token('fg-muted')));
    out.push(text(width - 130, date(c.time), token('fg-muted')));
    out.push('</g>');
  }
  const height = 40 * ROW_HEIGHT;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}"><rect width="100%" height="100%" fill="${token('bg')}"/>${out.join('')}</svg>`;
};

const args = process.argv.slice(2);
const svgAt = args.indexOf('--web-svg');
const svgFile = svgAt >= 0 ? args.splice(svgAt, 2)[1] : undefined;
const outDir = args[0] ?? '/tmp/gpui-graph';
mkdirSync(outDir, { recursive: true });
const real = repoCommits();
const datasets = { repo: extend(real), busy: widen(real) };
for (const [name, commits] of Object.entries(datasets)) {
  const result = layout(commits);
  writeFileSync(`${outDir}/${name}.bin`, encode(commits, result));
  writeFileSync(`${outDir}/${name}.json`, JSON.stringify(result.rows));
  process.stdout.write(
    `${name}: ${commits.length} rows (${name === 'repo' ? real.length : 0} from git), ` +
      `${result.graph.laneCount} lanes, ${result.chunk.edges.length / 6} edges, ` +
      `${result.graph.longEdgeCount} long\n`,
  );
  if (name === 'repo' && svgFile) writeFileSync(svgFile, webSvg(commits, result));
}
