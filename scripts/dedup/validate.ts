#!/usr/bin/env bun
/**
 * Inventory validator. Exit 1 with every problem listed.
 *   bun scripts/dedup/validate.ts --unit <slice> [--path <jsonl>] [--model sonnet|opus]
 *       [--tree <dir>]
 *   bun scripts/dedup/validate.ts --all [--tree <dir>]   (every slice plus manifest coverage;
 *       a limited GO in testdata/gate.json narrows the slices to its scope)
 *   bun scripts/dedup/validate.ts --schema               (record contract, for prompts)
 */
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { parseArgs } from 'node:util';
import {
  countLines,
  dataPath,
  MAX_BEHAVIOR_CHARS,
  ROOT,
  readBlobs,
  readJson,
  treeFiles,
} from './config';
import type { FileEntry } from './files';
import { loadGate } from './gate';
import { coverageProblems, type Manifest, type Slice, sliceClass } from './manifest';
import {
  type Decision,
  EDGE_KEYS,
  FILE_NONE_REASONS,
  KINDS_FOR_SKELETON,
  loadVocabulary,
  MODELS,
  type Model,
  parseLabel,
  RECORD_KINDS,
  schemaSummary,
  termSets,
  type Vocabulary,
} from './schema';
import type { SkeletonUnit } from './skeleton';

export interface UnitContext {
  slice: string;
  files: readonly string[];
  base: string;
  skeleton: readonly SkeletonUnit[];
  lineCounts: ReadonlyMap<string, number>;
  vocab: Vocabulary;
  /** Model the done marker must name; null accepts either. */
  model: Model | null;
}

type Obj = Record<string, unknown>;

const isObj = (v: unknown): v is Obj => typeof v === 'object' && v !== null && !Array.isArray(v);
const isInt = (v: unknown): v is number => Number.isInteger(v);

function checkLabel(at: string, r: Obj, ctx: UnitContext, out: string[]): void {
  const version = r.vocab;
  if (!isInt(version) || version < 1 || version > ctx.vocab.version) {
    out.push(`${at}: vocab must be an integer in 1..${ctx.vocab.version}`);
    return;
  }
  if (typeof r.label !== 'string') {
    out.push(`${at}: label missing`);
    return;
  }
  const parsed = parseLabel(r.label, false);
  if (!parsed) {
    out.push(`${at}: label "${r.label}" is not verb.object[.variant] in kebab case`);
    return;
  }
  const sets = termSets(ctx.vocab, version);
  const alias = ctx.vocab.aliases[parsed.verb];
  if (alias) out.push(`${at}: verb "${parsed.verb}" is an alias, use "${alias}"`);
  else if (!sets.verbs.has(parsed.verb)) out.push(`${at}: verb "${parsed.verb}" not in vocabulary`);
  if (!sets.objects.has(parsed.object)) {
    out.push(`${at}: object "${parsed.object}" not in vocabulary`);
  }
}

function checkEdge(at: string, edge: unknown, out: string[]): void {
  if (!isObj(edge)) {
    out.push(`${at}: edge must be an object with ${EDGE_KEYS.join(', ')}`);
    return;
  }
  for (const k of EDGE_KEYS) {
    const v = edge[k];
    if (typeof v !== 'string') out.push(`${at}: edge.${k} must be a string`);
    else if (v.length > MAX_BEHAVIOR_CHARS)
      out.push(`${at}: edge.${k} over ${MAX_BEHAVIOR_CHARS} chars`);
  }
  for (const k of Object.keys(edge)) {
    if (!(EDGE_KEYS as readonly string[]).includes(k)) out.push(`${at}: edge.${k} unknown key`);
  }
}

function checkTypes(at: string, r: Obj, out: string[]): void {
  for (const k of ['id', 'kind', 'name', 'file', 'behavior'] as const) {
    if (typeof r[k] !== 'string' || r[k] === '') out.push(`${at}: ${k} must be a non-empty string`);
  }
  for (const k of ['line', 'end', 'lines'] as const) {
    if (!isInt(r[k])) out.push(`${at}: ${k} must be an integer`);
  }
  if (typeof r.generic !== 'boolean') out.push(`${at}: generic must be a boolean`);
  if (typeof r.kind === 'string' && !(RECORD_KINDS as readonly string[]).includes(r.kind)) {
    out.push(`${at}: kind "${r.kind}" unknown`);
  }
  if (typeof r.behavior === 'string') {
    if (r.behavior.length > MAX_BEHAVIOR_CHARS) {
      out.push(`${at}: behavior over ${MAX_BEHAVIOR_CHARS} chars`);
    }
    if (r.behavior.includes('\n')) out.push(`${at}: behavior must be one line`);
  }
}

function checkRange(at: string, r: Obj, ctx: UnitContext, out: string[]): void {
  if (!isInt(r.line) || !isInt(r.end) || !isInt(r.lines)) return;
  if (r.line < 1 || r.end < r.line) out.push(`${at}: line..end ${r.line}..${r.end} is not a range`);
  if (r.lines !== r.end - r.line + 1) out.push(`${at}: lines ${r.lines} != end - line + 1`);
  const count = typeof r.file === 'string' ? ctx.lineCounts.get(r.file) : undefined;
  if (count !== undefined && r.end > count) {
    out.push(`${at}: end ${r.end} past the ${count} lines of ${String(r.file)} at base`);
  }
}

function checkRecord(at: string, r: Obj, ctx: UnitContext, out: string[]): void {
  checkTypes(at, r, out);
  if (r.generic === true || (r.edge !== undefined && r.edge !== null)) checkEdge(at, r.edge, out);
  if (r.proposed !== undefined && r.proposed !== null) {
    if (typeof r.proposed !== 'string' || !parseLabel(r.proposed, true)) {
      out.push(`${at}: proposed must be null or a label (new terms marked +)`);
    }
  }
  checkLabel(at, r, ctx, out);
  checkRange(at, r, ctx, out);
  if (typeof r.file === 'string' && !ctx.files.includes(r.file)) {
    out.push(`${at}: file ${r.file} is not in slice ${ctx.slice}`);
  }
}

function checkDone(at: string, d: Obj, ctx: UnitContext, records: number, out: string[]): void {
  if (d.slice !== ctx.slice) out.push(`${at}: slice-done names "${String(d.slice)}"`);
  if (!(MODELS as readonly string[]).includes(String(d.model))) {
    out.push(`${at}: model must be sonnet or opus`);
  } else if (ctx.model && d.model !== ctx.model) {
    out.push(`${at}: model "${String(d.model)}", decision says "${ctx.model}"`);
  }
  if (d.records !== records) out.push(`${at}: records ${String(d.records)}, found ${records}`);
  if (d.base !== ctx.base) out.push(`${at}: base ${String(d.base)}, manifest says ${ctx.base}`);
}

type Row = { n: number; obj: Obj };

function parseRows(raw: readonly string[], out: string[]): Row[] {
  const rows: Row[] = [];
  raw.forEach((text, i) => {
    if (text.trim() === '') return;
    try {
      const v: unknown = JSON.parse(text);
      if (isObj(v)) rows.push({ n: i + 1, obj: v });
      else out.push(`line ${i + 1}: not a JSON object`);
    } catch {
      out.push(`line ${i + 1}: not valid JSON`);
    }
  });
  return rows;
}

function checkAgainstSkeleton(at: string, obj: Obj, unit: SkeletonUnit, out: string[]): void {
  for (const k of ['file', 'line', 'end', 'name'] as const) {
    if (obj[k] !== unit[k]) out.push(`${at}: ${k} ${String(obj[k])} != skeleton ${unit[k]}`);
  }
  const allowed = KINDS_FOR_SKELETON[unit.kind] ?? [];
  if (!(allowed as readonly string[]).includes(String(obj.kind))) {
    out.push(`${at}: kind "${String(obj.kind)}" for skeleton kind ${unit.kind}`);
  }
}

/** Checks every record; returns the files that have one. */
function checkRecords(records: readonly Row[], ctx: UnitContext, out: string[]): Set<string> {
  const skeletonById = new Map(ctx.skeleton.map((u) => [u.id, u]));
  const seen = new Map<string, number>();
  const covered = new Set<string>();
  for (const { n, obj } of records) {
    const at = `line ${n}`;
    checkRecord(at, obj, ctx, out);
    const id = typeof obj.id === 'string' ? obj.id : '';
    if (seen.has(id)) out.push(`${at}: id ${id} repeats line ${seen.get(id)}`);
    seen.set(id, n);
    if (typeof obj.file === 'string') covered.add(obj.file);
    const unit = skeletonById.get(id);
    if (obj.added === true) {
      if (unit) out.push(`${at}: added record reuses skeleton id ${id}`);
      if (id !== `${String(obj.file)}#${String(obj.name)}@${String(obj.line)}`) {
        out.push(`${at}: added id must be <file>#<name>@<line>`);
      }
    } else if (unit) checkAgainstSkeleton(at, obj, unit, out);
    else out.push(`${at}: id ${id} is not in the skeleton`);
  }
  for (const u of ctx.skeleton) if (!seen.has(u.id)) out.push(`skeleton id ${u.id} has no record`);
  return covered;
}

function checkMarkers(
  markers: readonly Row[],
  covered: Set<string>,
  ctx: UnitContext,
  out: string[],
) {
  for (const { n, obj } of markers) {
    const at = `line ${n}`;
    if (typeof obj.file !== 'string' || !ctx.files.includes(obj.file)) {
      out.push(`${at}: file-none names a file outside slice ${ctx.slice}`);
      continue;
    }
    if (!(FILE_NONE_REASONS as readonly string[]).includes(String(obj.reason))) {
      out.push(`${at}: file-none reason must be one of ${FILE_NONE_REASONS.join(', ')}`);
    }
    if (covered.has(obj.file)) out.push(`${at}: file-none for ${obj.file}, which has records`);
    covered.add(obj.file);
  }
  for (const f of ctx.files) if (!covered.has(f)) out.push(`file ${f} has no record or file-none`);
}

/** Pure check of a slice file's lines against the skeleton, vocabulary and base. */
export function validateLines(raw: readonly string[], ctx: UnitContext): string[] {
  const out: string[] = [];
  const rows = parseRows(raw, out);
  if (rows.length === 0) return [...out, 'file holds no records'];
  const done = rows.filter((r) => r.obj.kind === 'slice-done');
  if (done.length !== 1 || rows[rows.length - 1].obj.kind !== 'slice-done') {
    out.push('slice-done must appear once, as the last line');
  }
  const body = rows.filter((r) => r.obj.kind !== 'slice-done');
  const markers = body.filter((r) => r.obj.kind === 'file-none');
  const records = body.filter((r) => r.obj.kind !== 'file-none');
  if (done.length === 1) checkDone(`line ${done[0].n}`, done[0].obj, ctx, records.length, out);
  checkMarkers(markers, checkRecords(records, ctx, out), ctx, out);
  return out;
}

export interface Tree {
  manifest: Manifest;
  entries: Map<string, FileEntry>;
  decision: Decision | null;
  vocab: Vocabulary;
  tree: string;
}

export function loadTree(tree: string): Tree {
  const manifest = readJson<Manifest>(dataPath(tree, 'manifest.json'));
  const files = readJson<{ files: FileEntry[] }>(dataPath(tree, 'files.json')).files;
  const decisionPath = dataPath(tree, 'calibration', 'decision.json');
  return {
    manifest,
    entries: new Map(files.map((f) => [f.path, f])),
    decision: existsSync(decisionPath) ? readJson<Decision>(decisionPath) : null,
    vocab: loadVocabulary(),
    tree,
  };
}

/** Model the finished slice must name: calibration slices are Opus, else the class decision. */
export function expectedModel(t: Tree, s: Slice): Model | null {
  if (s.calibration) return 'opus';
  return t.decision?.[sliceClass(s, t.entries)] ?? null;
}

export function validateSliceFile(
  t: Tree,
  slice: Slice,
  path: string,
  model: Model | null,
): string[] {
  if (!existsSync(path)) return [`${path}: missing`];
  const skeletonPath = dataPath(t.tree, 'skeleton', `${slice.id}.json`);
  if (!existsSync(skeletonPath)) return [`${skeletonPath}: missing, run skeleton.ts`];
  const blobs = readBlobs(t.manifest.base, slice.files);
  const lineCounts = new Map<string, number>();
  for (const [f, buf] of blobs) if (buf) lineCounts.set(f, countLines(buf.toString('utf8')));
  return validateLines(readFileSync(path, 'utf8').split('\n'), {
    slice: slice.id,
    files: slice.files,
    base: t.manifest.base,
    skeleton: readJson<SkeletonUnit[]>(skeletonPath),
    lineCounts,
    vocab: t.vocab,
    model,
  });
}

/** Problems of one slice's committed inventory file (or `path` for calibration runs). */
export function validateUnit(
  t: Tree,
  sliceId: string,
  opts: { path?: string; model?: Model } = {},
): string[] {
  const slice = t.manifest.slices.find((s) => s.id === sliceId);
  if (!slice) return [`unknown slice ${sliceId}`];
  const path = opts.path ?? dataPath(t.tree, 'inventory', `${sliceId}.jsonl`);
  return validateSliceFile(t, slice, path, opts.model ?? expectedModel(t, slice));
}

function main(): number {
  const { values: o } = parseArgs({
    options: {
      unit: { type: 'string' },
      all: { type: 'boolean', default: false },
      path: { type: 'string' },
      model: { type: 'string' },
      tree: { type: 'string' },
      schema: { type: 'boolean', default: false },
    },
  });
  if (o.schema) {
    console.log(schemaSummary());
    return 0;
  }
  const tree = resolve(o.tree ?? ROOT);
  const t = loadTree(tree);
  const problems: string[] = [];
  let checked = 0;
  if (o.all) {
    for (const p of coverageProblems(t.manifest, treeFiles(t.manifest.base))) {
      problems.push(`manifest: ${p}`);
    }
    const scope = loadGate(tree)?.scope;
    const slices = scope
      ? t.manifest.slices.filter((s) => scope.slices.includes(s.id))
      : t.manifest.slices;
    checked = slices.length;
    for (const s of slices) {
      for (const p of validateUnit(t, s.id)) problems.push(`${s.id}: ${p}`);
    }
  } else if (o.unit) {
    const model =
      o.model && (MODELS as readonly string[]).includes(o.model) ? (o.model as Model) : undefined;
    for (const p of validateUnit(t, o.unit, {
      path: o.path ? resolve(o.path) : undefined,
      model,
    })) {
      problems.push(p);
    }
  } else {
    console.error('validate: pass --unit <slice>, --all or --schema');
    return 2;
  }
  for (const p of problems) console.error(`validate: ${p}`);
  if (problems.length > 0) {
    console.error(`validate: ${problems.length} problem(s)`);
    return 1;
  }
  console.log(`validate: clean (${o.all ? `${checked} slices` : o.unit})`);
  return 0;
}

if (import.meta.main) process.exit(main());
