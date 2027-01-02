#!/usr/bin/env bun
/**
 * The rules over the agent texts, read from the registry's data file
 * (`kira-agent-texts/testdata/registry.json`, kept current by that crate's tests): no copy of a
 * default in source, no filler, no prohibition in a Space default, each rendered example within
 * its budget line. Run from the repo root.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const CRATE = 'apps/kira-space-gpui/crates/kira-agent-texts';
const REGISTRY = `${CRATE}/testdata/registry.json`;
const BUDGET = `${CRATE}/testdata/budget.tsv`;

type Entry = { id: string; apps: string[]; default: string; rendered: string };

const SKIP_DIRS = new Set([
  '.git',
  'node_modules',
  'target',
  'dist',
  'bindings',
  '.codegraph',
  'testdata',
  'docs',
  'tests',
  'testing',
  'test-results',
  '.claude',
]);
const SKIP_TREES = new Set(['internal/llmprompts', 'internal/flowtest', CRATE]);
const SOURCE = /\.(go|ts|vue|rs)$/;
const TEST_FILE = /(_test\.go|\.(spec|test)\.ts|\.d\.ts)$/;

/** What a copy of a default carries: its first 48 characters, or all of one 24 to 47 long. */
const LONG = 48;
const SHORT = 24;

const PROTECTED = /\{\{.*?\}\}|`[^`]*`|"[^"\n]*"/gs;
const OFFER = /\bnever\b|only through|not in bash|change nothing/gi;
const FILLER =
  /\b(please|just|simply|basically|actually|really|very|of course|certainly|kindly|in order to|make sure|note that|it is important|you should|feel free)\b|→/gi;

function* sources(dir: string): Generator<string> {
  for (const item of readdirSync(dir || '.', { withFileTypes: true })) {
    const path = dir ? join(dir, item.name) : item.name;
    if (item.isDirectory()) {
      if (!SKIP_DIRS.has(item.name) && !SKIP_TREES.has(path)) yield* sources(path);
    } else if (SOURCE.test(item.name) && !TEST_FILE.test(item.name)) {
      yield path;
    }
  }
}

function copies(entries: Entry[]): string[] {
  const needles = entries
    .filter((e) => e.default.length >= SHORT)
    .map((e) => {
      const text = e.default.slice(0, LONG);
      return { id: e.id, text, quoted: JSON.stringify(text).slice(1, -1) };
    });
  const out: string[] = [];
  for (const path of sources('')) {
    const source = readFileSync(path, 'utf8');
    for (const { id, text, quoted } of needles) {
      if (source.includes(text) || source.includes(quoted)) {
        out.push(`${path}: copies the default of ${id}`);
      }
    }
  }
  return out;
}

function style(entries: Entry[]): string[] {
  return entries.flatMap((e) => {
    const text = e.default.replace(PROTECTED, ' ');
    const filler = [...text.matchAll(FILLER)].map(
      (m) =>
        `${e.id}: filler "${m[0].toLowerCase()}" (docs/WORKING_AGREEMENT.md Communication style)`,
    );
    if (!e.apps.includes('space')) return filler;
    const forbids = [...text.matchAll(OFFER)].map(
      (m) =>
        `${e.id}: "${m[0].toLowerCase()}" forbids; Space prompts offer (docs/architecture/agents.md "Kira never blocks agent tools")`,
    );
    return [...filler, ...forbids];
  });
}

function budget(entries: Entry[]): string[] {
  const out: string[] = [];
  const max = new Map<string, number>();
  readFileSync(BUDGET, 'utf8')
    .split('\n')
    .forEach((line, i) => {
      if (line === '' || line.startsWith('#')) return;
      const [id, n] = line.split('\t');
      if (id === undefined || !/^\d+$/.test(n ?? '')) {
        out.push(`${BUDGET}:${i + 1}: want <id><TAB><max runes>`);
        return;
      }
      max.set(id, Number(n));
    });
  for (const e of entries) {
    const limit = max.get(e.id);
    max.delete(e.id);
    const size = [...e.rendered].length;
    if (limit === undefined) {
      out.push(`${e.id}: no size budget; write it terse and add a line to ${BUDGET}`);
    } else if (size > limit) {
      out.push(
        `${e.id}: ${size} characters, budget ${limit}; tighten it (docs/WORKING_AGREEMENT.md Communication style) or raise the line in ${BUDGET}`,
      );
    }
  }
  for (const id of max.keys()) {
    out.push(`${id}: budget line for no registry entry; remove it from ${BUDGET}`);
  }
  return out;
}

const entries = JSON.parse(readFileSync(REGISTRY, 'utf8')) as Entry[];
const problems = [...copies(entries), ...style(entries), ...budget(entries)].sort();
if (problems.length > 0) {
  console.error(problems.join('\n'));
  console.error(`prompts: ${problems.length} problem(s)`);
  process.exit(1);
}
console.log('prompts: every agent text has one source, is terse and within budget.');
