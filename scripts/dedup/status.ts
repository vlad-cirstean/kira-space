#!/usr/bin/env bun
/**
 * Unit state from disk only, for the stage loops (calibration C, map M, adjudication J).
 *   bun scripts/dedup/status.ts --stage C|M|J|P [--stream A-D] [--round <n>] --next
 *   bun scripts/dedup/status.ts [--stage <s>] --summary [--require-done]
 * `--next` prints `none` or one JSON line {unit, state, stream, step, paths}. States: pending (no
 * file), partial (file without a valid result), uncommitted-valid, done (valid and committed).
 * `--stage M` exits 1 while testdata/gate.json is missing or says no-go; a limited GO keeps only
 * its scope slices as units. `--tree <dir>` is the worktree holding the files (default: this
 * checkout).
 */
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { dataPath, git, gitOk, ROOT, readJson, STREAMS } from './config';
import { loadGate } from './gate';
import { checkUnitFile } from './p808validate';
import {
  DECISIONS,
  GUARD_KINDS,
  type Guard,
  type Model,
  REFUTE_OUTCOMES,
  type Shard,
} from './schema';
import { loadTree, type Tree, validateUnit } from './validate';

export type UnitState = 'pending' | 'partial' | 'uncommitted-valid' | 'done';
export type Stage = 'C' | 'M' | 'J' | 'P';

export interface Unit {
  unit: string;
  stage: Stage;
  stream: string;
  /** Files of the unit relative to the tree, in step order. */
  paths: string[];
  steps: string[];
}

export interface UnitStatus extends Unit {
  state: UnitState;
  step: string | null;
}

const MODEL_RUNS: readonly Model[] = ['sonnet', 'opus'];

export function calibrationPath(slice: string, model: Model, round: number): string {
  const base = round === 1 ? 'calibration' : `calibration/round${round}`;
  return `scripts/dedup/testdata/${base}/${model}/${slice}.jsonl`;
}

function listUnits(t: Tree, stage: Stage, round: number): Unit[] {
  if (stage === 'P') {
    const path = dataPath(t.tree, 'p808', 'units.json');
    if (!existsSync(path)) return [];
    return readJson<
      { unit: string; exp: string; stream: string; paths: string[]; steps?: string[] }[]
    >(path).map((u) => ({
      unit: u.unit,
      stage,
      stream: u.stream,
      paths: u.paths,
      steps: u.steps ?? u.paths.map(() => u.exp),
    }));
  }
  if (stage === 'M') {
    const gate = loadGate(t.tree);
    if (!gate || gate.decision === 'no-go') return [];
    const scope = gate.scope ? new Set(gate.scope.slices) : null;
    return t.manifest.slices
      .filter((s) => !scope || scope.has(s.id))
      .map((s) => ({
        unit: s.id,
        stage,
        stream: s.stream,
        paths: [`scripts/dedup/testdata/inventory/${s.id}.jsonl`],
        steps: ['map'],
      }));
  }
  if (stage === 'C') {
    // Calibration slices cluster in a few streams; spread the runs over all four.
    return t.manifest.slices
      .filter((s) => s.calibration)
      .flatMap((s) => MODEL_RUNS.map((model) => ({ s, model })))
      .map(({ s, model }, i) => ({
        unit: `${s.id}:${model}:${round}`,
        stage,
        stream: STREAMS[i % STREAMS.length],
        paths: [calibrationPath(s.id, model, round)],
        steps: [`map-${model}`],
      }));
  }
  const shardsPath = dataPath(t.tree, 'shards.json');
  if (!existsSync(shardsPath)) return [];
  return readJson<{ shards: Shard[] }>(shardsPath).shards.map((s) => ({
    unit: s.id,
    stage,
    stream: s.stream,
    paths: [
      `scripts/dedup/testdata/verdicts/${s.id}.adjudicate.json`,
      `scripts/dedup/testdata/verdicts/${s.id}.refute.json`,
    ],
    steps: ['adjudicate', 'refute'],
  }));
}

/** Problems of a verdict file: one entry per shard candidate, with an allowed outcome. */
export function verdictProblems(
  kind: 'adjudicate' | 'refute',
  text: string,
  ids: string[],
): string[] {
  let data: unknown;
  try {
    data = JSON.parse(text);
  } catch {
    return ['not valid JSON'];
  }
  if (!Array.isArray(data)) return ['not a JSON array'];
  const out: string[] = [];
  const field = kind === 'adjudicate' ? 'decision' : 'outcome';
  const allowed: readonly string[] = kind === 'adjudicate' ? DECISIONS : REFUTE_OUTCOMES;
  const seen = new Set<string>();
  for (const e of data as Record<string, unknown>[]) {
    const id = String(e?.candidate);
    if (!ids.includes(id)) out.push(`candidate ${id} is not in the shard`);
    if (seen.has(id)) out.push(`candidate ${id} repeats`);
    seen.add(id);
    if (!allowed.includes(String(e?.[field])))
      out.push(`${id}: ${field} must be one of ${allowed.join(', ')}`);
    const guard = e?.guard as Record<string, unknown> | undefined;
    if (
      kind === 'adjudicate' &&
      guard !== undefined &&
      !(
        GUARD_KINDS.includes(guard?.kind as Guard['kind']) &&
        typeof guard.rule === 'string' &&
        typeof guard.why === 'string'
      )
    )
      out.push(`${id}: guard needs kind (${GUARD_KINDS.join(', ')}), rule and why`);
  }
  for (const id of ids) if (!seen.has(id)) out.push(`candidate ${id} has no entry`);
  return out;
}

function committed(tree: string, path: string): boolean {
  if (!gitOk(['ls-files', '--error-unmatch', '--', path], tree)) return false;
  return git(['status', '--porcelain', '--', path], tree).trim() === '';
}

function fileState(t: Tree, u: Unit, i: number): UnitState {
  const rel = u.paths[i];
  const abs = resolve(t.tree, rel);
  if (!existsSync(abs)) return 'pending';
  let problems: string[];
  if (u.stage === 'J') {
    const shard = readJson<{ shards: Shard[] }>(dataPath(t.tree, 'shards.json')).shards.find(
      (s) => s.id === u.unit,
    );
    problems = verdictProblems(
      u.steps[i] as 'adjudicate' | 'refute',
      readFileSync(abs, 'utf8'),
      shard?.candidates ?? [],
    );
  } else if (u.stage === 'P') {
    problems =
      u.steps[i] === 'b'
        ? validateUnit(t, u.unit.slice(2), { path: abs, model: 'sonnet' as Model })
        : checkUnitFile(u.steps[i], abs);
  } else if (u.stage === 'M') {
    problems = validateUnit(t, u.unit);
  } else {
    const [slice, model] = u.unit.split(':');
    problems = validateUnit(t, slice, { path: abs, model: model as Model });
  }
  if (problems.length > 0) return 'partial';
  return committed(t.tree, rel) ? 'done' : 'uncommitted-valid';
}

export function unitStatus(t: Tree, u: Unit): UnitStatus {
  const states = u.paths.map((_, i) => fileState(t, u, i));
  const order: UnitState[] = ['partial', 'uncommitted-valid', 'pending'];
  const worst = order.find((s) => states.includes(s)) ?? 'done';
  const at = states.indexOf(worst);
  return { ...u, state: worst, step: worst === 'done' ? null : u.steps[at] };
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      stage: { type: 'string' },
      stream: { type: 'string' },
      round: { type: 'string', default: '1' },
      tree: { type: 'string' },
      next: { type: 'boolean', default: false },
      summary: { type: 'boolean', default: false },
      'require-done': { type: 'boolean', default: false },
    },
  });
  const t = loadTree(resolve(o.tree ?? ROOT));
  const round = Number(o.round);
  const stages = (o.stage ? [o.stage] : ['C', 'M', 'J']) as Stage[];
  if (o.stage === 'M') {
    const gate = loadGate(t.tree);
    if (!gate || gate.decision === 'no-go') {
      console.error(
        `status: stage M closed, gate ${gate ? 'says no-go' : 'missing (scripts/dedup/testdata/gate.json)'}`,
      );
      return 1;
    }
  }
  if (o.next) {
    if (stages.length !== 1) {
      console.error('status: --next needs --stage');
      return 2;
    }
    const first = listUnits(t, stages[0], round)
      .filter((u) => !o.stream || u.stream === o.stream)
      .map((u) => unitStatus(t, u))
      .find((s) => s.state !== 'done');
    console.log(first ? JSON.stringify(first) : 'none');
    return 0;
  }
  if (!o.summary) {
    console.error('status: pass --next or --summary');
    return 2;
  }
  let pending = 0;
  for (const stage of stages) {
    const rounds = stage === 'C' ? [1, 2] : [round];
    for (const r of rounds) {
      const statuses = listUnits(t, stage, r).map((u) => unitStatus(t, u));
      const label = stage === 'C' ? `C round ${r}` : stage;
      for (const stream of STREAMS) {
        const mine = statuses.filter((s) => s.stream === stream);
        const n = (state: UnitState) => mine.filter((s) => s.state === state).length;
        pending += mine.length - n('done');
        console.log(
          `${label} stream ${stream}: ${mine.length} units, done ${n('done')}, ` +
            `uncommitted-valid ${n('uncommitted-valid')}, partial ${n('partial')}, pending ${n('pending')}`,
        );
      }
    }
  }
  return o['require-done'] && pending > 0 ? 1 : 0;
}

if (import.meta.main) process.exit(main());
