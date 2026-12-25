// GPUI against GPUI, by `compareTrees` and `judge` with no accepted rows: those speak of the web
// app. The committed look is one text dump per state, the reduced tree the compare reads, one line
// a node or text, its values as JSON. `--before` holds two runs' dumps against each other.

import { existsSync, mkdirSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import type { Rect } from '@workbench/testing/ui/driver/host.ts';
import { compareTrees, type Finding } from './pairs';
import { judge, type Labels, markdown, type StateCount, summary } from './report';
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

export interface Held {
  states: string[];
  /** The side held to; null when it has no such state. */
  left: (state: string) => Promise<((now: Dump) => ReturnType<typeof compareTrees>) | null>;
  right: (state: string) => Promise<Dump | null>;
  labels: Labels;
  /** Findings every state name brings by itself. */
  named?: (state: string) => Finding[];
  /** How many differences are printed; the report has them grouped. */
  shown: number;
  report?: string;
  out: (text: string) => void;
  title: string;
}

/** Holds each state's run against the other side, and says whether that failed: a value differs, or
 * a state has no dump on a side. */
export async function hold(held: Held): Promise<boolean> {
  const [leftName, rightName] = held.labels;
  const findings: Finding[] = [];
  const counts: StateCount[] = [];
  const missing: { state: string; side: string }[] = [];
  const unsettled: string[] = [];
  for (const state of held.states) {
    findings.push(...(held.named?.(state) ?? []));
    const [compare, dump] = [await held.left(state), await held.right(state)];
    if (!compare) missing.push({ state, side: leftName });
    if (!dump) missing.push({ state, side: rightName });
    if (!compare || !dump) continue;
    if (dump.unsettled) {
      unsettled.push(state);
      continue;
    }
    const compared = compare(dump);
    findings.push(...compared.findings);
    counts.push({
      state,
      nodes: compared.nodes,
      values: compared.values,
      differ: compared.findings.length,
      unmeasured: [],
    });
  }

  const judged = judge(findings, held.states, false, []);
  const report = { judged, states: counts, missing, unsettled };
  if (held.report) await Bun.write(held.report, markdown(report, held.labels));
  for (const { state, side } of missing) held.out(`no ${side} dump: ${state}`);
  for (const state of unsettled) held.out(`never at rest: ${state}`);
  for (const f of judged.failed.slice(0, held.shown)) {
    const text = f.text === undefined ? '' : ` ${JSON.stringify(f.text)}`;
    held.out(
      `${f.state}: ${f.testid}${text} ${f.prop}: ${leftName} ${f.web}, ${rightName} ${f.gpui}`,
    );
  }
  if (judged.failed.length > held.shown) held.out(`and ${judged.failed.length - held.shown} more`);
  const where = held.report ? `; ${held.report}` : '';
  held.out(`${held.title}: ${summary(report)}${where}`);
  return judged.failed.length + missing.length + unsettled.length > 0;
}

/** Two runs' dumps of one state. */
export const changed = (before: Dump) => (now: Dump) =>
  compareTrees(now.state, reduce(before).root, reduce(now).root);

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

const namesIn = (dir: string, ext: string): string[] =>
  existsSync(dir)
    ? readdirSync(dir).flatMap((file) => (file.endsWith(ext) ? [file.slice(0, -ext.length)] : []))
    : [];

const chosen = (names: string[], only: RegExp | null): string[] =>
  [...new Set(names)].filter((state) => only?.test(state) ?? true).sort();

const unlisted = (state: string): Finding[] =>
  STATES.includes(state)
    ? []
    : [{ state, testid: '(state)', attrs: {}, prop: 'listed', web: 'no', gpui: 'no' }];

const SHOWN = 40;

async function rewrite(run: Run, states: string[]): Promise<boolean> {
  mkdirSync(BASELINE_DIR, { recursive: true });
  let written = 0;
  let failed = false;
  for (const state of states) {
    const dump = await run.dumpOf(state);
    const why = !dump ? 'no dump' : dump.unsettled ? 'never at rest' : null;
    if (!STATES.includes(state)) run.out(`not listed in states.ts: ${state}`);
    if (why) run.out(`${why}: ${state}`);
    failed ||= why !== null || !STATES.includes(state);
    if (why) continue;
    await Bun.write(join(BASELINE_DIR, `${state}.txt`), printDump(dump as Dump));
    written += 1;
  }
  run.out(`look baseline: ${written} dumps written to ${BASELINE_DIR}`);
  return failed;
}

/** Compares against the committed dumps, or rewrites them, and says whether that failed. */
export async function runBaseline(run: Run): Promise<boolean> {
  const all = run.drawn ? run.dumped : [...STATES, ...run.dumped, ...namesIn(BASELINE_DIR, '.txt')];
  const states = chosen(all, run.only);
  if (states.length === 0) {
    run.out('look baseline: no state to look at');
    return true;
  }
  if (run.update) return rewrite(run, states);
  return hold({
    states,
    left: async (state) => {
      const file = Bun.file(join(BASELINE_DIR, `${state}.txt`));
      if (!(await file.exists())) return null;
      const committed = await file.text();
      return (now) => against(committed, now);
    },
    right: run.dumpOf,
    labels: ['baseline', 'run'],
    named: unlisted,
    shown: SHOWN,
    report: run.report,
    out: run.out,
    title: 'look baseline',
  });
}

interface Before {
  /** A dump directory of an earlier GPUI run: a `$KIRA_LOOK` copy, or its `gpui` side. */
  before: string;
  dumped: string[];
  dumpOf: (state: string) => Promise<Dump | null>;
  only: RegExp | null;
  report: string;
  out: (text: string) => void;
}

/** Lists every value that changed between two GPUI runs, over the states either of them drew. */
export async function runBefore(run: Before): Promise<boolean> {
  const side = join(run.before, 'gpui');
  const dir = existsSync(side) ? side : run.before;
  const earlier = namesIn(dir, '.json');
  if (earlier.length === 0) {
    run.out(`no dumps under ${dir}`);
    return true;
  }
  return hold({
    states: chosen([...earlier, ...run.dumped], run.only),
    left: async (state) => {
      const file = Bun.file(join(dir, `${state}.json`));
      return (await file.exists()) ? changed((await file.json()) as Dump) : null;
    },
    right: run.dumpOf,
    labels: ['before', 'after'],
    shown: Number.POSITIVE_INFINITY,
    report: run.report,
    out: run.out,
    title: 'look before and after',
  });
}
