// The committed GPUI look: one text dump per state, the reduced tree the compare reads, one line a
// node or text, its values as JSON. A dump is held against a run's by `compareTrees` and `judge`,
// with no accepted rows: those speak of the web app.

import { existsSync, mkdirSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import type { Rect } from '@workbench/testing/ui/driver/host.ts';
import { compareTrees, type Finding } from './pairs';
import { judge, markdown, type StateCount, summary } from './report';
import { STATES } from './states';
import { type Dump, type LookNode, type LookText, reduce, SIDES } from './tree';

const BASELINE_DIR = resolve(import.meta.dir, '../../../kira-space/tests/visual/__gpui__');

/** What the compare reads of a mark's attributes. */
const ATTRS = ['data-icon', 'data-row'];

const round = (value: number): number => Math.round(value * 100) / 100;
const rect = ({ x, y, w, h }: Rect) => [x, y, w, h].map(round);
const unrect = ([x = 0, y = 0, w = 0, h = 0]: number[] = []): Rect => ({ x, y, w, h });

/** Key order is the file's order. An undefined value is left out. */
const textData = (text: LookText) => ({
  x: round(text.x),
  right: round(text.right),
  cy: round(text.cy),
  cut: text.cut ? rect(text.cut) : undefined,
  truncated: text.truncated || undefined,
  runs: text.segments.map((s) => [s.start, s.end, s.colour, s.size, s.weight, s.family]),
});

function nodeData(node: LookNode) {
  const kept = Object.entries(node.attrs).filter(([name]) => ATTRS.includes(name));
  const attrs = kept.length > 0 ? Object.fromEntries(kept) : undefined;
  // A masked node's content changes by itself, its size with it: only its presence is compared.
  if (node.masked) return { attrs, masked: true };
  const borders = SIDES.flatMap((side) => {
    const edge = node.borders[side];
    return edge ? [[side, [round(edge.width), edge.colour]]] : [];
  });
  return {
    attrs,
    box: rect(node.box),
    cut: node.cut ? rect(node.cut) : undefined,
    bg: node.background,
    painted: node.painted || undefined,
    borders: borders.length > 0 ? Object.fromEntries(borders) : undefined,
    radius: node.radius.some(Boolean) ? node.radius.map(round) : undefined,
    opacity: node.opacity === 1 ? undefined : round(node.opacity),
    ink: node.ink ?? undefined,
  };
}

function lines(node: LookNode, depth: number, into: string[]): void {
  const indent = '  '.repeat(depth);
  into.push(`${indent}${JSON.stringify(node.testid)} ${JSON.stringify(nodeData(node))}`);
  for (const text of node.texts) {
    into.push(`${indent}  text ${JSON.stringify(text.text)} ${JSON.stringify(textData(text))}`);
  }
  for (const child of node.children) lines(child, depth + 1, into);
}

export function printDump(dump: Dump): string {
  const into: string[] = [];
  lines(reduce(dump).root, 0, into);
  return `${into.join('\n')}\n`;
}

const LINE = /^( *)(text )?("(?:[^"\\]|\\.)*") (\{.*\})$/;

function textFrom(text: string, data: ReturnType<typeof textData>): LookText {
  return {
    text,
    x: data.x,
    right: data.right,
    cy: data.cy,
    cut: data.cut ? unrect(data.cut) : null,
    truncated: data.truncated ?? false,
    segments: data.runs.map(([start, end, colour, size, weight, family]) => ({
      start: start as number,
      end: end as number,
      colour: colour as string,
      size: size as number | null,
      weight: weight as number | null,
      family: family as string | null,
    })),
  };
}

function nodeFrom(testid: string, data: Partial<ReturnType<typeof nodeData>>): LookNode {
  const full = data as Exclude<ReturnType<typeof nodeData>, { masked: boolean }>;
  return {
    testid,
    attrs: (data.attrs ?? {}) as Record<string, string>,
    box: unrect(full.box),
    cut: full.cut ? unrect(full.cut) : null,
    background: full.bg,
    painted: full.painted ?? false,
    borders: Object.fromEntries(
      Object.entries((full.borders ?? {}) as Record<string, [number, string]>).map(
        ([side, [width, colour]]) => [side, { width, colour }],
      ),
    ),
    radius: full.radius ?? [0, 0, 0, 0],
    opacity: full.opacity ?? 1,
    ink: full.ink ?? null,
    masked: 'masked' in data,
    texts: [],
    children: [],
  };
}

function parseDump(source: string): LookNode {
  const open: LookNode[] = [];
  for (const [at, line] of source.split('\n').entries()) {
    if (!line) continue;
    const found = LINE.exec(line);
    const depth = (found?.[1]?.length ?? 0) / 2;
    const parent = open[depth - 1];
    if (!found || (depth > 0 && !parent)) throw new Error(`no dump line: ${at + 1}: ${line}`);
    const [name, data] = [JSON.parse(found[3] as string), JSON.parse(found[4] as string)];
    if (found[2]) {
      parent?.texts.push(textFrom(name, data));
      continue;
    }
    const node = nodeFrom(name, data);
    parent?.children.push(node);
    open.length = depth;
    open.push(node);
  }
  if (!open[0]) throw new Error('an empty dump');
  return open[0];
}

/** The committed text against a run's dump, which goes through the same text first: both sides are
 * rounded alike, and an unchanged screen compares equal. */
export function against(committed: string, dump: Dump) {
  return compareTrees(dump.state, parseDump(committed), parseDump(printDump(dump)));
}

interface Run {
  /** States the run wrote a dump of. */
  dumped: string[];
  dumpOf: (state: string) => Promise<Dump | null>;
  only: RegExp | null;
  /** Look at what the run drew, not at every listed state. */
  drawn: boolean;
  update: boolean;
  report: string;
  out: (text: string) => void;
}

const committedNames = (): string[] =>
  existsSync(BASELINE_DIR)
    ? readdirSync(BASELINE_DIR).flatMap((file) =>
        file.endsWith('.txt') ? [file.slice(0, -'.txt'.length)] : [],
      )
    : [];

const SHOWN = 40;

/** Compares, or rewrites, and says whether that failed. */
export async function runBaseline(run: Run): Promise<boolean> {
  const all = run.drawn ? run.dumped : [...STATES, ...run.dumped, ...committedNames()];
  const states = [...new Set(all)].filter((state) => run.only?.test(state) ?? true).sort();
  if (states.length === 0) {
    run.out('look baseline: no state to look at');
    return true;
  }
  if (run.update) mkdirSync(BASELINE_DIR, { recursive: true });

  const findings: Finding[] = [];
  const counts: StateCount[] = [];
  const missing: { state: string; side: string }[] = [];
  const unsettled: string[] = [];
  let written = 0;
  for (const state of states) {
    if (!STATES.includes(state)) {
      findings.push({ state, testid: '(state)', attrs: {}, prop: 'listed', web: 'no', gpui: 'no' });
    }
    const dump = await run.dumpOf(state);
    if (!dump) {
      missing.push({ state, side: 'GPUI' });
      continue;
    }
    if (dump.unsettled) {
      unsettled.push(state);
      continue;
    }
    const path = join(BASELINE_DIR, `${state}.txt`);
    const file = Bun.file(path);
    if (run.update) {
      await Bun.write(path, printDump(dump));
      written += 1;
      continue;
    }
    if (!(await file.exists())) {
      missing.push({ state, side: 'committed' });
      continue;
    }
    const compared = against(await file.text(), dump);
    findings.push(...compared.findings);
    counts.push({
      state,
      nodes: compared.nodes,
      values: compared.values,
      differ: compared.findings.length,
      unmeasured: [],
    });
  }

  const judged = judge(findings, states, false, []);
  const report = { judged, states: counts, missing, unsettled };
  await Bun.write(run.report, markdown(report, ['baseline', 'now']));
  for (const { state, side } of missing) run.out(`no ${side} dump: ${state}`);
  for (const f of judged.failed.slice(0, SHOWN)) {
    const text = f.text === undefined ? '' : ` ${JSON.stringify(f.text)}`;
    run.out(`${f.state}: ${f.testid}${text} ${f.prop}: baseline ${f.web}, now ${f.gpui}`);
  }
  if (judged.failed.length > SHOWN) run.out(`and ${judged.failed.length - SHOWN} more`);
  if (run.update) run.out(`look baseline: ${written} dumps written to ${BASELINE_DIR}`);
  else run.out(`look baseline: ${summary(report)}; ${run.report}`);
  return judged.failed.length + missing.length + unsettled.length > 0;
}
