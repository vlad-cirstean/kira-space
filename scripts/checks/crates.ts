#!/usr/bin/env bun
/**
 * Crate rules of the GPUI workspace. Usage: bun run lint:crates; `crates.ts dependents <name...>`
 * prints the named crates and everything depending on them. Every hit fails.
 *
 * Each member declares `[package.metadata.kira] layer`, so a new crate cannot escape the rules.
 * A slice never depends on a slice. Views (`ui`, `widget`, `slice`) never depend on
 * `kira-backend`. Only a `test` crate turns on a `test-support` feature. Only `kira-backend` names
 * the sidecar.
 */
import { readFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { git, ROOT } from '../dedup/config';
import { type CargoPackage, cargoMetadata, WORKSPACE_DIR } from './cargo';

export const LAYERS = [
  'wire',
  'backend',
  'query',
  'i18n',
  'ui',
  'core',
  'widget',
  'slice',
  'app',
  'test',
  'poc',
];
const VIEW_LAYERS = new Set(['ui', 'widget', 'slice']);
const BACKEND = 'kira-backend';
const TEST_SUPPORT = 'test-support';
/** The sidecar's binary name in a string, or the client type behind `Backend`. */
const NAMES_SIDECAR = /"[^"\n]*\bkira-backend\b[^"\n]*"|\bkira_backend::sidecar\b|\bSidecar::/;

export interface Hit {
  crate: string;
  message: string;
}

const layerOf = (p: CargoPackage) => p.metadata?.kira?.layer;

export function crateHits(packages: readonly CargoPackage[]): Hit[] {
  const hits: Hit[] = [];
  const layers = new Map(packages.map((p) => [p.name, layerOf(p)]));
  for (const p of packages) {
    const layer = layerOf(p);
    const hit = (message: string) => hits.push({ crate: p.name, message });
    if (!layer) {
      hit('no `[package.metadata.kira] layer` in its manifest');
      continue;
    }
    if (!LAYERS.includes(layer)) hit(`unknown layer "${layer}" (one of ${LAYERS.join(', ')})`);
    for (const d of p.dependencies) {
      if (layer === 'slice' && d.path && layers.get(d.name) === 'slice')
        hit(`slice depends on slice ${d.name}; move the shared part down`);
      if (VIEW_LAYERS.has(layer) && d.name === BACKEND)
        hit(`a ${layer} crate depends on ${BACKEND}; views go through queries`);
      if (layer !== 'test' && d.features.includes(TEST_SUPPORT))
        hit(`turns on ${d.name}'s ${TEST_SUPPORT}; only test crates may`);
    }
    for (const [name, enables] of Object.entries(p.features)) {
      if (layer !== 'test' && enables.some((e) => e.endsWith(`/${TEST_SUPPORT}`)))
        hit(`feature "${name}" turns on ${TEST_SUPPORT}; only test crates may`);
    }
  }
  return hits;
}

/** `files` maps a `.rs` path inside a crate to its text. */
export function sidecarHits(crate: string, files: ReadonlyMap<string, string>): Hit[] {
  if (crate === BACKEND) return [];
  const hits: Hit[] = [];
  for (const [path, text] of files) {
    text.split('\n').forEach((line, i) => {
      if (/^\s*\/\//.test(line) || !NAMES_SIDECAR.test(line)) return;
      hits.push({ crate, message: `${path}:${i + 1} names the sidecar; only ${BACKEND} may` });
    });
  }
  return hits;
}

/** The named crates plus every crate that depends on one of them, however far. */
export function dependents(packages: readonly CargoPackage[], names: readonly string[]): string[] {
  const unknown = names.filter((n) => !packages.some((p) => p.name === n));
  if (unknown.length > 0) throw new Error(`no such crate: ${unknown.join(', ')}`);
  const out = new Set(names);
  for (let size = 0; size !== out.size; ) {
    size = out.size;
    for (const p of packages) {
      if (p.dependencies.some((d) => d.path && out.has(d.name))) out.add(p.name);
    }
  }
  return [...out].sort();
}

function sources(p: CargoPackage): Map<string, string> {
  const dir = relative(ROOT, dirname(p.manifest_path));
  const paths = git(['ls-files', '-z', '--', `${dir}/*.rs`])
    .split('\0')
    .filter(Boolean);
  return new Map(paths.map((path) => [path, readFileSync(join(ROOT, path), 'utf8')]));
}

async function main(args: string[]): Promise<number> {
  const { packages } = await cargoMetadata(true);
  if (args[0] === 'dependents') {
    console.log(dependents(packages, args.slice(1)).join('\n'));
    return 0;
  }
  const hits = [
    ...crateHits(packages),
    ...packages.flatMap((p) => sidecarHits(p.name, sources(p))),
  ];
  for (const h of hits) console.error(`lint:crates: ${h.crate}: ${h.message}`);
  if (hits.length > 0) return 1;
  console.log(`lint:crates: ${packages.length} crates of ${WORKSPACE_DIR} hold every rule.`);
  return 0;
}

if (import.meta.main) process.exit(await main(process.argv.slice(2)));
