#!/usr/bin/env bun
/**
 * Licence check, Go, JS and Rust. Usage: bun run lint:licenses [--update]
 * Rule: docs/WORKING_AGREEMENT.md "Code and dependencies" (fully open source). Every installed
 * package is classified against `licensePolicy.json`; failures are ratcheted lower-only, keyed
 * `<go|js|rust>:<name>@<version>:<unknown|review|deny|direct-unreviewed>`. Offline: reads
 * node_modules, the Go module cache and `cargo metadata`. A `review` licence passes only through an
 * `accepted` row naming that exact licence.
 */
import { existsSync, lstatSync, readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import parseSpdx from 'spdx-expression-parse';
import { ROOT, readJson, runCmd } from '../dedup/config';
import { type CargoMetadata, cargoMetadata } from './cargo';
import { goModuleDirs, osPasses, run } from './gotool';
import { type Metrics, runRatchet } from './ratchet';

type Verdict = 'allow' | 'review' | 'unknown' | 'deny';
type Eco = 'go' | 'js' | 'rust';

interface Policy {
  allow: string[];
  deny: string[];
  review: string[];
  packages: Record<Eco, Record<string, { license: string; note: string }>>;
  accepted: Record<Eco, Record<string, { license: string; note: string }>>;
  direct: Record<Eco, Record<string, { reviewed: string }>>;
}

export interface Pkg {
  name: string;
  version: string;
  /** Raw licence expression; empty when the package declares none. */
  license: string;
}

type SpdxNode =
  | { license: string }
  | { left: SpdxNode; conjunction: 'and' | 'or'; right: SpdxNode };

const policy = readJson<Policy>(join(ROOT, 'scripts', 'checks', 'licensePolicy.json'));
const RANK: Verdict[] = ['allow', 'review', 'unknown', 'deny'];

function idPattern(pattern: string): RegExp {
  return new RegExp(`^${pattern.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*')}$`);
}
const matchers = (list: string[]) => list.map(idPattern);
const ALLOW = matchers(policy.allow);
const DENY = matchers(policy.deny);
const REVIEW = matchers(policy.review);

function classifyId(id: string): Verdict {
  const hit = (m: RegExp[]) => m.some((r) => r.test(id));
  if (hit(DENY)) return 'deny';
  if (hit(ALLOW)) return 'allow';
  return hit(REVIEW) ? 'review' : 'unknown';
}

/** `OR` passes with its best branch, `AND` needs its worst. */
function classifyNode(n: SpdxNode): Verdict {
  if ('license' in n) return classifyId(n.license);
  const [a, b] = [RANK.indexOf(classifyNode(n.left)), RANK.indexOf(classifyNode(n.right))];
  return RANK[n.conjunction === 'or' ? Math.min(a, b) : Math.max(a, b)];
}

function classify(expr: string): Verdict {
  const raw = expr.trim();
  // Raw first: `SEE LICENSE IN x` and `UNLICENSED` are not SPDX and never parse.
  if (!raw) return 'unknown';
  if (DENY.some((r) => r.test(raw))) return 'deny';
  try {
    return classifyNode(parseSpdx(raw) as SpdxNode);
  } catch {
    return 'unknown';
  }
}

/** Verdict of a package after the `packages` override, keyed by name (any version). */
export function verdict(eco: Eco, p: Pkg): Verdict {
  const license = policy.packages[eco][p.name]?.license ?? p.license;
  const v = classify(license);
  return v === 'review' && policy.accepted[eco][p.name]?.license === license ? 'allow' : v;
}

/** Third-party crates and the direct ones; `/` is Cargo's old spelling of `OR`. */
export function rustPackages(meta: CargoMetadata): { all: Pkg[]; direct: Set<string> } {
  const members = new Set(meta.workspace_members);
  const all: Pkg[] = [];
  const direct = new Set<string>();
  for (const p of meta.packages) {
    if (!members.has(p.id)) {
      const license = (p.license ?? '').replace(/\s*\/\s*/g, ' OR ');
      all.push({ name: p.name, version: p.version, license });
      continue;
    }
    for (const d of p.dependencies) if (!d.path) direct.add(d.name);
  }
  return { all, direct };
}

// JS: every real (non-symlink) package directory under every node_modules, including bun's
// `.bun/<id>/node_modules` store and nested ones. Workspace packages are symlinks and skipped.

function readPkg(dir: string): Pkg | null {
  const file = join(dir, 'package.json');
  if (!existsSync(file)) return null;
  const j = readJson<{
    name?: string;
    version?: string;
    license?: string | { type?: string };
    licenses?: { type?: string }[];
  }>(file);
  if (!j.name || !j.version) return null;
  const lic =
    typeof j.license === 'string'
      ? j.license
      : (j.license?.type ?? j.licenses?.map((l) => l.type).join(' OR ') ?? '');
  return { name: j.name, version: j.version, license: lic };
}

const isRealDir = (p: string) => {
  const s = lstatSync(p, { throwIfNoEntry: false });
  return !!s && s.isDirectory() && !s.isSymbolicLink();
};

function walkNodeModules(nm: string, out: Map<string, Pkg>): void {
  if (!isRealDir(nm)) return;
  for (const e of readdirSync(nm)) {
    if (e === '.bun') {
      for (const id of readdirSync(join(nm, '.bun')))
        walkNodeModules(join(nm, '.bun', id, 'node_modules'), out);
      continue;
    }
    if (e.startsWith('.')) continue;
    const dirs = e.startsWith('@')
      ? readdirSync(join(nm, e)).map((s) => join(nm, e, s))
      : [join(nm, e)];
    for (const d of dirs) {
      if (!isRealDir(d)) continue;
      const p = readPkg(d);
      if (p) out.set(`${p.name}@${p.version}`, p);
      walkNodeModules(join(d, 'node_modules'), out);
    }
  }
}

interface Workspace {
  dir: string;
  json: Record<string, Record<string, string> | string | string[] | undefined>;
}

function workspaces(): Workspace[] {
  const root = readJson<{ workspaces: string[] }>(join(ROOT, 'package.json'));
  const dirs = ['.'];
  for (const pattern of root.workspaces) {
    for (const m of new Bun.Glob(`${pattern}/package.json`).scanSync({ cwd: ROOT })) {
      dirs.push(m.slice(0, -'/package.json'.length));
    }
  }
  return dirs.map((dir) => ({ dir, json: readJson(join(ROOT, dir, 'package.json')) }));
}

function readJsPackages(ws: Workspace[]): Map<string, Pkg> {
  const out = new Map<string, Pkg>();
  for (const w of ws) walkNodeModules(join(ROOT, w.dir, 'node_modules'), out);
  return out;
}

/** Lock entries (`name@version`) with no installed directory: platform binaries, optional peers. */
function uninstalledLockEntries(installed: Map<string, Pkg>): string[] {
  const lock = Bun.JSONC.parse(readFileSync(join(ROOT, 'bun.lock'), 'utf8')) as {
    packages: Record<string, [string]>;
  };
  return Object.values(lock.packages)
    .map((t) => t[0])
    .filter((id) => !id.includes('@workspace:') && !installed.has(id))
    .sort();
}

const DEP_FIELDS = ['dependencies', 'devDependencies', 'optionalDependencies', 'peerDependencies'];

function directJs(ws: Workspace[]): Set<string> {
  const own = new Set(ws.map((w) => w.json.name as string));
  const out = new Set<string>();
  for (const w of ws) {
    for (const f of DEP_FIELDS) {
      for (const [name, range] of Object.entries((w.json[f] as Record<string, string>) ?? {})) {
        if (!own.has(name) && !range.startsWith('workspace:')) out.add(name);
      }
    }
  }
  return out;
}

// Go: per module, `go list -deps -test` package set (test deps included, since `go-licenses report
// ./...` skips them), one pass per OS, then `go-licenses report` over it.

interface GoMod {
  Require?: { Path: string; Indirect?: boolean }[];
}

async function goDirect(dir: string): Promise<string[]> {
  const j = JSON.parse(
    await run(['go', 'mod', 'edit', '-json'], { cwd: join(ROOT, dir) }),
  ) as GoMod;
  return (j.Require ?? []).filter((r) => !r.Indirect).map((r) => r.Path);
}

async function goPass(
  dir: string,
  pass: ReturnType<typeof osPasses>[number],
  bin: string,
): Promise<{ libs: Map<string, string>; mods: Map<string, Pkg> }> {
  const cwd = join(ROOT, dir);
  const env = {
    ...pass.env,
    ...(pass.tags.length ? { GOFLAGS: `-tags=${pass.tags.join(',')}` } : {}),
  };
  const list = await run(
    [
      'go',
      'list',
      '-deps',
      '-test',
      '-f',
      '{{if and (not .Standard) .Module}}{{if not .Module.Main}}{{.ImportPath}} {{.Module.Path}} {{.Module.Version}}{{end}}{{end}}',
      './...',
    ],
    { cwd, env },
  );
  const modOf = new Map<string, Pkg>();
  for (const line of list.split('\n').filter(Boolean)) {
    const [pkg, name, version] = line.split(' ');
    modOf.set(pkg, { name, version, license: '' });
  }
  const report = await run([bin, 'report', ...modOf.keys()], { cwd, env });
  const libs = new Map<string, string>();
  const mods = new Map<string, Pkg>();
  for (const line of report.split('\n').filter(Boolean)) {
    // `name,url,licence`; the licence id never holds a comma. A directory with several licence
    // files has one line each, so a library is a (name, licence) pair.
    const parts = line.split(',');
    const name = parts[0];
    const license = parts[parts.length - 1];
    libs.set(`${name}\t${license}`, license);
    // A library is a package, or the directory (a module root or a parent) its licence sits in.
    const m =
      modOf.get(name) ??
      [...modOf.values()]
        .filter(
          (x) => name === x.name || name.startsWith(`${x.name}/`) || x.name.startsWith(`${name}/`),
        )
        .sort((a, b) => b.name.length - a.name.length)[0];
    if (!m) throw new Error(`go-licenses reported ${name}, which is not in go list`);
    // A module with several licences (one per package) is classified on each.
    const key = `${m.name}@${m.version}`;
    const prev = mods.get(key);
    mods.set(key, {
      ...m,
      license: prev && prev.license !== license ? `${prev.license} AND ${license}` : license,
    });
  }
  return { libs, mods };
}

type Flag = (eco: Eco, p: Pkg, reason: string, text: string) => void;

async function measureRust(flag: Flag, info: string[]) {
  const rust = rustPackages(await cargoMetadata());
  for (const p of rust.all) {
    const v = verdict('rust', p);
    if (v !== 'allow') flag('rust', p, v, `licence "${p.license || '(none)'}"`);
  }
  const licences = rust.all.map((p) => p.license || '(none)');
  info.push(`rust: ${rust.all.length} crates read, ${new Set(licences).size} licence expressions`);
  for (const name of [...rust.direct].sort()) {
    if (!policy.direct.rust[name])
      flag(
        'rust',
        { name, version: '*', license: '' },
        'direct-unreviewed',
        'add a `direct.rust` entry after reviewing for community-edition or gated features',
      );
  }
  const present = new Set(rust.all.map((p) => p.name));
  const unused = Object.keys(policy.accepted.rust).filter((n) => !present.has(n));
  if (unused.length) info.push(`stale accepted entries (remove): ${unused.join(', ')}`);
  const stale = Object.keys(policy.direct.rust).filter((n) => !rust.direct.has(n));
  return { direct: rust.direct.size, stale };
}

async function measure() {
  const metrics: Metrics = {};
  const detail = new Map<string, string>();
  const info: string[] = [];
  const flag = (eco: Eco, p: Pkg, reason: string, text: string) => {
    const key = `${eco}:${p.name}@${p.version}:${reason}`;
    metrics[key] = 1;
    detail.set(key, text);
  };
  const histogram = (items: Iterable<string>) => {
    const h: Record<string, number> = {};
    for (const l of items) h[l || '(none)'] = (h[l || '(none)'] ?? 0) + 1;
    return JSON.stringify(Object.fromEntries(Object.entries(h).sort(([, a], [, b]) => b - a)));
  };

  // JS
  const ws = workspaces();
  const js = readJsPackages(ws);
  for (const p of js.values()) {
    const v = verdict('js', p);
    if (v !== 'allow') flag('js', p, v, `licence "${p.license || '(none)'}"`);
  }
  const lockOnly = uninstalledLockEntries(js);
  info.push(
    `js: ${js.size} packages read, licences ${histogram([...js.values()].map((p) => p.license))}`,
  );
  info.push(`js: ${lockOnly.length} lock entries not installed here (not ratcheted)`);
  const jsDirect = directJs(ws);
  for (const name of [...jsDirect].sort()) {
    if (!policy.direct.js[name])
      flag(
        'js',
        { name, version: '*', license: '' },
        'direct-unreviewed',
        'add a `direct.js` entry after reviewing for community-edition or gated features',
      );
  }

  // Go
  await runCmd(['sh', join('scripts', 'install-go-licenses.sh')], ROOT, { env: process.env });
  const gopath = (await run(['go', 'env', 'GOPATH'], { cwd: ROOT })).trim();
  const bin = join(gopath, 'bin', 'go-licenses');
  const goDirectDeps = new Set<string>();
  for (const dir of goModuleDirs()) {
    const libs = new Map<string, string>();
    const mods = new Map<string, Pkg>();
    for (const pass of osPasses(dir)) {
      const r = await goPass(dir, pass, bin);
      for (const [k, v] of r.libs) libs.set(k, v);
      for (const [k, v] of r.mods) mods.set(k, v);
    }
    for (const p of mods.values()) {
      const v = verdict('go', p);
      if (v !== 'allow') flag('go', p, v, `licence "${p.license}"`);
    }
    info.push(`go ${dir}: ${libs.size} libraries, licences ${histogram(libs.values())}`);
    for (const d of await goDirect(dir)) goDirectDeps.add(d);
  }
  const rust = await measureRust(flag, info);

  for (const name of [...goDirectDeps].sort()) {
    if (!policy.direct.go[name])
      flag(
        'go',
        { name, version: '*', license: '' },
        'direct-unreviewed',
        'add a `direct.go` entry after reviewing for community-edition or gated features',
      );
  }
  info.push(
    `direct dependencies: ${jsDirect.size} js, ${goDirectDeps.size} go, ${rust.direct} rust`,
  );
  const stale = [
    ...Object.keys(policy.direct.js).filter((n) => !jsDirect.has(n)),
    ...Object.keys(policy.direct.go).filter((n) => !goDirectDeps.has(n)),
    ...rust.stale,
  ];
  if (stale.length) info.push(`stale direct entries (remove): ${stale.join(', ')}`);

  return { metrics, info, detail: (k: string) => [detail.get(k) ?? ''] };
}

if (import.meta.main) {
  process.exit(
    await runRatchet({
      name: 'lint:licenses',
      baselinePath: join(ROOT, 'scripts', 'checks', 'baselines', 'licenses.json'),
      measure,
    }),
  );
}
