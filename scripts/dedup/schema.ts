/** Inventory record schema and controlled vocabulary of the duplication audit. */

import { join } from 'node:path';
import { MAX_BEHAVIOR_CHARS, MAX_VARIANT_WORDS, readJson, TOOL_DIR } from './config';

export const RECORD_KINDS = [
  'func',
  'method',
  'component',
  'composable',
  'store',
  'class',
  'type',
  'const',
  'shell-fn',
  'ci-job',
  'sql-file',
  'css-file',
  'file',
] as const;
export type RecordKind = (typeof RECORD_KINDS)[number];

/** Record kinds a skeleton unit kind may take (agents refine `function` to `composable`). */
export const KINDS_FOR_SKELETON: Record<string, readonly RecordKind[]> = {
  function: ['func', 'composable'],
  method: ['method'],
  component: ['component'],
  class: ['class'],
  store: ['store'],
  'shell-fn': ['shell-fn'],
  'ci-job': ['ci-job'],
  'sql-file': ['sql-file'],
  'css-file': ['css-file'],
  file: ['file'],
};

export const FILE_NONE_REASONS = [
  'types only',
  're-exports',
  'constants only',
  'config',
  'empty',
] as const;

export const EDGE_KEYS = ['err', 'order', 'cancel', 'other'] as const;
export const MODELS = ['sonnet', 'opus'] as const;
export type Model = (typeof MODELS)[number];

export interface Edge {
  err: string;
  order: string;
  cancel: string;
  other: string;
}

export interface InventoryRecord {
  id: string;
  kind: RecordKind;
  name: string;
  file: string;
  line: number;
  end: number;
  lines: number;
  generic: boolean;
  label: string;
  behavior: string;
  edge?: Edge;
  proposed?: string | null;
  vocab: number;
  added?: true;
}

export interface FileNoneMarker {
  kind: 'file-none';
  file: string;
  reason: (typeof FILE_NONE_REASONS)[number];
}

export interface SliceDoneMarker {
  kind: 'slice-done';
  slice: string;
  model: Model;
  records: number;
  base: string;
}

export interface AcceptedTerm {
  term: string;
  kind: 'verb' | 'object';
  family: string;
  version: number;
  reason: string;
}

export interface Vocabulary {
  version: number;
  verbs: string[];
  objects: Record<string, string[]>;
  aliases: Record<string, string>;
  accepted: AcceptedTerm[];
}

export interface Decision {
  go: Model;
  frontend: Model;
  test: Model;
}

export function loadVocabulary(path: string = join(TOOL_DIR, 'vocabulary.json')): Vocabulary {
  return readJson<Vocabulary>(path);
}

/** Verb and object sets valid at `version`: base lists plus accepted terms up to that version. */
export function termSets(
  v: Vocabulary,
  version: number,
): { verbs: Set<string>; objects: Set<string> } {
  const verbs = new Set(v.verbs);
  const objects = new Set(Object.values(v.objects).flat());
  for (const a of v.accepted) {
    if (a.version > version) continue;
    (a.kind === 'verb' ? verbs : objects).add(a.term);
  }
  return { verbs, objects };
}

const KEBAB = /^[a-z][a-z0-9]*(?:-[a-z0-9]+)*$/;

/** Splits `verb.object[.variant]`; null when malformed. `+` marks proposed new terms. */
export function parseLabel(
  label: string,
  allowNew: boolean,
): { verb: string; object: string; variant: string | null } | null {
  const parts = label.split('.');
  if (parts.length < 2 || parts.length > 3) return null;
  const norm = parts.map((p) => (allowNew && p.startsWith('+') ? p.slice(1) : p));
  if (!norm.every((p) => KEBAB.test(p))) return null;
  if (parts.length === 3 && norm[2].split('-').length > MAX_VARIANT_WORDS) return null;
  return { verb: norm[0], object: norm[1], variant: norm[2] ?? null };
}

/** One-line statement of the record contract, for prompts. */
export function schemaSummary(): string {
  return [
    'One JSON object per line. Fields: id, kind, name, file, line, end, lines (= end - line + 1),',
    `generic (bool), label (verb.object[.variant], variant <= ${MAX_VARIANT_WORDS} kebab words),`,
    `behavior (<= ${MAX_BEHAVIOR_CHARS} chars, one line), edge {err, order, cancel, other} on generic`,
    'records (each <= 120 chars, "" when nothing notable), proposed (null or a label with +new terms),',
    'vocab (vocabulary version). Added records carry "added": true.',
    `kind is one of ${RECORD_KINDS.join(', ')}.`,
  ].join('\n');
}

export const CANDIDATE_TYPES = ['dup', 'pattern', 'family', 'library', 'dead', 'ui'] as const;
export type CandidateType = (typeof CANDIDATE_TYPES)[number];

export interface CandidateMember {
  id: string;
  file: string;
  line: number;
  end: number;
  lines: number;
  generic: boolean;
  label: string;
}

export interface Candidate {
  id: string;
  type: CandidateType;
  capability: string | null;
  sources: string[];
  members: CandidateMember[];
  estLines: number;
  exempt: string | null;
}

export const DECISIONS = [
  'merge',
  'merge-partial',
  'keep',
  'delete',
  'use-library',
  'not-duplicate',
] as const;
export const REFUTE_OUTCOMES = ['upheld', 'weakened', 'refuted'] as const;

export interface Shard {
  id: string;
  stream: string;
  candidates: string[];
  lines: number;
}
