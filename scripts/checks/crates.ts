#!/usr/bin/env bun
/**
 * Crate rules of the GPUI workspace. Usage: bun run lint:crates; `crates.ts dependents <name...>`
 * prints the named crates and everything depending on them. Every hit fails.
 *
 * Each member declares `[package.metadata.kira] layer`, so a new crate cannot escape the rules.
 * A slice never depends on a slice. Views (`ui`, `widget`, `slice`) depend on `kira-backend` in
 * tests only. A `query` crate never depends on a `ui` crate, the `core` crate on no `widget` or
 * `slice`. Any crate may depend on a `base` crate; a `base` crate depends on `base` crates only,
 * and the `i18n` crate on no other crate of this repo. Outside a `test` crate, only a
 * dev-dependency turns on a `test-support` feature. Only `kira-backend` names the sidecar, and the
 * app where it starts it.
 *
 * A `runner` crate depends on `base` and `runner` crates only; only `runner`, `service` and `test`
 * crates depend on it.
 *
 * The Rust backend (layers `base`, `service`, `assembly` and `runner`, and the crates
 * `kira-backend` and `kira-wire`) reaches no `gpui` crate and no crate of a layer of the app, through
 * any number of crates. Only `app` and `test` depend on `assembly`; only `assembly`, `service` and
 * `test` on `service`. A `base`, `service`, `assembly` or `runner` crate forbids `unsafe` in each
 * crate root, unless `UNSAFE_ALLOWED` names it, and no profile aborts on panic.
 */
import { readFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { git, ROOT } from '../dedup/config';
import { type CargoDep, type CargoPackage, cargoMetadata, WORKSPACE_DIR } from './cargo';

export const LAYERS = [
  'base',
  'wire',
  'backend',
  'query',
  'i18n',
  'ui',
  'core',
  'widget',
  'slice',
  'service',
  'assembly',
  'runner',
  'app',
  'test',
  'poc',
];
const VIEW_LAYERS = new Set(['ui', 'widget', 'slice']);
/** Layers a layer's crates never depend on. */
const BARRED: Record<string, readonly string[]> = {
  query: ['ui'],
  core: ['widget', 'slice'],
};
/** Layers whose crates are reached by the layers listed, and no other. */
const DEPENDED_ON_BY: Record<string, readonly string[]> = {
  assembly: ['app', 'test'],
  service: ['assembly', 'service', 'test'],
  runner: ['runner', 'service', 'test'],
};
const BACKEND_SIDE_LAYERS = new Set(['base', 'service', 'assembly', 'runner']);
const BACKEND_SIDE_CRATES = new Set(['kira-backend', 'kira-wire']);
/** Layers no backend-side crate reaches, however far. */
const APP_LAYERS = new Set(['query', 'i18n', 'ui', 'core', 'widget', 'slice', 'app']);
const GPUI = /^gpui($|[_-])/;
/** Backend-side crates that may hold `unsafe`, each with its reason. */
const UNSAFE_ALLOWED: Record<string, string> = {
  'kira-process': "`pre_exec` starts a child in its own session; std's `setsid` is unstable",
};
const FORBID_UNSAFE = /^#!\[forbid\(unsafe_code\)\]/m;
const CRATE_ROOT = /\/src\/(?:lib\.rs|main\.rs|bin\/[^/]+\.rs|bin\/[^/]+\/main\.rs)$/;
/** The one file outside `kira-backend` that starts the sidecar. */
const SIDECAR_STARTER = { crate: 'kira-app', file: '/kira-app/src/start.rs' };
const BACKEND = 'kira-backend';
const TEST_SUPPORT = 'test-support';
/** The sidecar's binary name in a string, or the client type behind `Backend`. */
const NAMES_SIDECAR = /"[^"\n]*\bkira-backend\b[^"\n]*"|\bkira_backend::sidecar\b|\bSidecar::/;

export interface Hit {
  crate: string;
  message: string;
}

const layerOf = (p: CargoPackage) => p.metadata?.kira?.layer;

/** What one dependency of the layered crate `p` breaks. */
function dependencyHits(
  p: CargoPackage,
  d: CargoDep,
  layers: ReadonlyMap<string, string | undefined>,
): string[] {
  const layer = layerOf(p) ?? '';
  const hits: string[] = [];
  const inner = d.path && d.name !== p.name;
  const theirs = inner ? layers.get(d.name) : undefined;
  if (layer === 'slice' && theirs === 'slice')
    hits.push(`slice depends on slice ${d.name}; move the shared part down`);
  // A dev-dependency stays in tests, which drive a view on the fake backend.
  if (VIEW_LAYERS.has(layer) && d.name === BACKEND && d.kind !== 'dev')
    hits.push(`a ${layer} crate depends on ${BACKEND}; views go through queries`);
  if (inner && layer === 'i18n' && theirs !== 'base')
    hits.push(`the i18n crate depends on ${d.name}; only base crates`);
  if (inner && layer === 'base' && theirs !== 'base')
    hits.push(`a base crate depends on ${d.name}; only base crates`);
  // The runner program links these: nothing of the desktop comes with them.
  if (inner && layer === 'runner' && theirs !== 'base' && theirs !== 'runner')
    hits.push(`a runner crate depends on ${d.name}; only base and runner crates`);
  if (theirs && BARRED[layer]?.includes(theirs))
    hits.push(`a ${layer} crate depends on the ${theirs} crate ${d.name}`);
  const users = theirs ? DEPENDED_ON_BY[theirs] : undefined;
  if (users && !users.includes(layer))
    hits.push(
      `a ${layer} crate depends on the ${theirs} crate ${d.name}; only ${users.join(', ')}`,
    );
  if (layer !== 'test' && d.kind !== 'dev' && d.features.includes(TEST_SUPPORT))
    hits.push(`turns on ${d.name}'s ${TEST_SUPPORT}; only test crates may`);
  return hits;
}

/** What a backend-side crate reaches that only the app may. Dev-dependencies of `p` count. */
function reachHits(p: CargoPackage, packages: ReadonlyMap<string, CargoPackage>): string[] {
  if (!BACKEND_SIDE_LAYERS.has(layerOf(p) ?? '') && !BACKEND_SIDE_CRATES.has(p.name)) return [];
  const hits: string[] = [];
  const seen = new Set([p.name]);
  const todo: { deps: CargoDep[]; via: string[] }[] = [{ deps: p.dependencies, via: [] }];
  for (let next = todo.shift(); next; next = todo.shift()) {
    for (const d of next.deps) {
      if (seen.has(d.name)) continue;
      seen.add(d.name);
      const through = next.via.length > 0 ? ` through ${next.via.join(', ')}` : '';
      if (GPUI.test(d.name)) hits.push(`reaches ${d.name}${through}; the backend has no UI`);
      const inner = d.path ? packages.get(d.name) : undefined;
      if (!inner) continue;
      const theirs = layerOf(inner) ?? '';
      if (APP_LAYERS.has(theirs)) hits.push(`reaches the ${theirs} crate ${d.name}${through}`);
      todo.push({
        deps: inner.dependencies.filter((x) => x.kind !== 'dev'),
        via: [...next.via, d.name],
      });
    }
  }
  return hits;
}

/** `files` maps the path of each `.rs` file of a crate to its text. */
export function unsafeHits(p: CargoPackage, files: ReadonlyMap<string, string>): Hit[] {
  if (!BACKEND_SIDE_LAYERS.has(layerOf(p) ?? '') || p.name in UNSAFE_ALLOWED) return [];
  return [...files]
    .filter(([path, text]) => CRATE_ROOT.test(path) && !FORBID_UNSAFE.test(text))
    .map(([path]) => ({ crate: p.name, message: `${path} lacks #![forbid(unsafe_code)]` }));
}

/** An aborting profile would end the app on the first panic of a service. */
export function panicHits(manifest: string): Hit[] {
  const { profile = {} } = Bun.TOML.parse(manifest) as {
    profile?: Record<string, { panic?: string }>;
  };
  return Object.entries(profile)
    .filter(([, settings]) => settings.panic === 'abort')
    .map(([name]) => ({ crate: WORKSPACE_DIR, message: `profile ${name} sets panic = "abort"` }));
}

export function crateHits(packages: readonly CargoPackage[]): Hit[] {
  const hits: Hit[] = [];
  const layers = new Map(packages.map((p) => [p.name, layerOf(p)]));
  const byName = new Map(packages.map((p) => [p.name, p]));
  for (const p of packages) {
    const layer = layerOf(p);
    const hit = (message: string) => hits.push({ crate: p.name, message });
    if (!layer) {
      hit('no `[package.metadata.kira] layer` in its manifest');
      continue;
    }
    if (!LAYERS.includes(layer)) hit(`unknown layer "${layer}" (one of ${LAYERS.join(', ')})`);
    for (const d of p.dependencies) {
      for (const message of dependencyHits(p, d, layers)) hit(message);
    }
    for (const message of reachHits(p, byName)) hit(message);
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
    if (crate === SIDECAR_STARTER.crate && path.endsWith(SIDECAR_STARTER.file)) continue;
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
    ...panicHits(readFileSync(join(ROOT, WORKSPACE_DIR, 'Cargo.toml'), 'utf8')),
    ...packages.flatMap((p) => {
      const files = sources(p);
      return [...sidecarHits(p.name, files), ...unsafeHits(p, files)];
    }),
  ];
  for (const h of hits) console.error(`lint:crates: ${h.crate}: ${h.message}`);
  if (hits.length > 0) return 1;
  console.log(`lint:crates: ${packages.length} crates of ${WORKSPACE_DIR} hold every rule.`);
  return 0;
}

if (import.meta.main) process.exit(await main(process.argv.slice(2)));
