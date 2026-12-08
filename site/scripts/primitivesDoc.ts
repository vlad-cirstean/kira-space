/** Checks docs/architecture/primitives.md: table shape, live owners, known and covered families. */
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Violation } from './docsRules';

const DOC = join('docs', 'architecture', 'primitives.md');
const FAMILIES_FILE = join('scripts', 'dedup', 'families.ts');
const HEADER = ['Functionality', 'Owner', 'Family', 'Extend when'];

interface Row {
  readonly line: number;
  readonly owners: string[];
  readonly family: string;
}

function cells(line: string): string[] {
  return line
    .trim()
    .replace(/^\||\|$/g, '')
    .split('|')
    .map((c) => c.trim());
}

function run(root: string, cmd: string, args: string[]): string {
  const r = spawnSync(cmd, args, { cwd: root, encoding: 'utf8' });
  return r.status === 0 ? r.stdout : '';
}

function npmNames(root: string): Set<string> {
  const names = new Set<string>();
  for (const file of run(root, 'git', ['ls-files', '*package.json']).split('\n')) {
    if (!file || file.includes('node_modules')) continue;
    const pkg = JSON.parse(readFileSync(join(root, file), 'utf8')) as Record<string, unknown>;
    for (const key of ['dependencies', 'devDependencies']) {
      for (const name of Object.keys((pkg[key] ?? {}) as Record<string, string>)) names.add(name);
    }
  }
  return names;
}

function goModules(root: string): string[] {
  const path = join(root, 'go.mod');
  if (!existsSync(path)) return [];
  const mods: string[] = [];
  for (const m of readFileSync(path, 'utf8').matchAll(/^\s*(?:require\s+)?(\S+)\s+v[\w.+-]+/gm)) {
    mods.push(m[1] as string);
  }
  return mods;
}

/** Resolves `lib:` names; each lookup loads its source once, on first use. */
function libResolver(root: string, goroot?: string): (name: string) => boolean {
  let npm: Set<string> | undefined;
  let mods: string[] | undefined;
  let stdlib: string | undefined = goroot;
  return (name) => {
    if (name.split('/')[0]?.includes('.')) {
      mods ??= goModules(root);
      if (mods.some((m) => name === m || name.startsWith(`${m}/`))) return true;
    }
    npm ??= npmNames(root);
    if (npm.has(name)) return true;
    if (/^[a-z][a-z0-9/]*$/.test(name)) {
      stdlib ??= run(root, 'go', ['env', 'GOROOT']).trim();
      if (stdlib && existsSync(join(stdlib, 'src', name))) return true;
    }
    return name in globalThis;
  };
}

/** Family ids, and ids whose object literal names a library or an owner path (`lib:`, `notIn:`). */
function familyIds(root: string): { all: Set<string>; guarded: Set<string> } {
  const text = readFileSync(join(root, FAMILIES_FILE), 'utf8');
  const body = text.slice(text.indexOf('export const FAMILIES'));
  const all = new Set<string>();
  const guarded = new Set<string>();
  for (const block of body.split('\n  {\n').slice(1)) {
    const id = /id: '([^']+)'/.exec(block)?.[1];
    if (!id) continue;
    all.add(id);
    if (/\blib:|\bnotIn:/.test(block)) guarded.add(id);
  }
  return { all, guarded };
}

export function checkPrimitives(root: string, opts: { goroot?: string } = {}): Violation[] {
  const out: Violation[] = [];
  const add = (line: number, rule: string, message: string) => out.push({ line, rule, message });
  const lines = readFileSync(join(root, DOC), 'utf8').split('\n');
  const head = lines.findIndex((l) => l.trimStart().startsWith('|'));
  if (head < 0 || cells(lines[head] as string).join('|') !== HEADER.join('|')) {
    add(Math.max(head, 0) + 1, 'A1', `header row must be ${HEADER.join(' | ')}`);
    return out;
  }
  const rows: Row[] = [];
  for (
    let i = head + 2;
    i < lines.length && (lines[i] as string).trimStart().startsWith('|');
    i++
  ) {
    const c = cells(lines[i] as string);
    const line = i + 1;
    const family = c[2] ?? '';
    const owners = (c[1] ?? '').split(',').map((o) => o.trim());
    if (c.length !== 4) {
      add(line, 'A1', `row has ${c.length} cells, want 4`);
    } else if (!/^(`[a-z0-9-]+`|-)$/.test(family)) {
      add(line, 'A1', 'family cell must be a backticked id or -');
    } else if (!owners.every((o) => /^`[^`\s]+`$/.test(o))) {
      add(line, 'A1', 'owner cell must hold comma-separated backticked entries');
    } else {
      rows.push({
        line,
        owners: owners.map((o) => o.slice(1, -1)),
        family: family.replace(/`/g, ''),
      });
    }
  }
  const resolveLib = libResolver(root, opts.goroot);
  const { all, guarded } = familyIds(root);
  for (const row of rows) {
    for (const owner of row.owners) {
      const ok = owner.startsWith('lib:')
        ? resolveLib(owner.slice(4))
        : existsSync(join(root, owner));
      if (!ok) add(row.line, 'A2', `owner ${owner} not found`);
    }
    if (row.family !== '-' && !all.has(row.family)) {
      add(row.line, 'A3', `unknown family ${row.family}`);
    }
  }
  const covered = new Set(rows.map((r) => r.family));
  for (const id of guarded) {
    if (!covered.has(id))
      add(head + 1, 'A4', `family ${id} has a library or owner path and no row`);
  }
  return out;
}
