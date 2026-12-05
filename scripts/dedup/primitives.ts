#!/usr/bin/env bun
/**
 * Index of the shared primitives the repo already guards, for planners and reviewers doing a reuse
 * search. Usage: bun run dup:primitives. Prints to stdout, never committed: generated from the
 * guards themselves (U rules, N rules, families, workbench behaviour exports) so it cannot drift.
 * `--root <dir>` reads the guards of another checkout (a replay case worktree); a missing guard
 * file leaves its section empty.
 */
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { ROOT } from './config';
import { FAMILIES } from './families';

const read = (path: string): string => (existsSync(path) ? readFileSync(path, 'utf8') : '');

/** `U<n>` ids with their message, from the `id@@files@@exempt@@message@@regex` heredoc. */
export function uiRules(script: string): { id: string; message: string; owners: string }[] {
  const body = /<<GUARDS\n([\s\S]*?)\nGUARDS/.exec(script)?.[1] ?? '';
  return body.split('\n').flatMap((line) => {
    const [id, , owners, message] = line.split('@@');
    return /^U\d+$/.test(id ?? '') && message ? [{ id, message, owners: owners ?? '' }] : [];
  });
}

/** `N<n>` rules from the header comment: each starts a sentence, first sentence kept. */
export function conventionRules(source: string): { id: string; text: string }[] {
  const header = /\/\*\*([\s\S]*?)\*\//.exec(source)?.[1] ?? '';
  const text = header
    .split('\n')
    .map((l) => l.replace(/^\s*\* ?/, ''))
    .join('\n')
    .replace(/\n(?!\n)/g, ' ');
  const out: { id: string; text: string }[] = [];
  for (const m of text.matchAll(/(?:^|\s)(N\d+) (.+?\.)(?=\s|$)/g)) {
    out.push({ id: m[1], text: m[2] });
  }
  return out;
}

function behaviourExports(root: string): string[] {
  const dir = join(root, 'packages', 'workbench', 'src', 'behaviour');
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((n) => n.endsWith('.ts') && !n.endsWith('.spec.ts'))
    .sort()
    .flatMap((n) => {
      const src = readFileSync(join(dir, n), 'utf8');
      const names = [
        ...src.matchAll(/^export (?:async )?(?:function|const|class|interface|type) (\w+)/gm),
      ].map((m) => m[1]);
      return names.length > 0 ? [`${n.replace(/\.ts$/, '')}: ${names.join(', ')}`] : [];
    });
}

function main(): number {
  const { values: o } = parseArgs({ options: { root: { type: 'string' } } });
  const root = resolve(o.root ?? ROOT);
  const out = [
    '# UI primitives (scripts/check-ui-primitives.sh): rule, rule message [owner files]',
  ];
  for (const r of uiRules(read(join(root, 'scripts', 'check-ui-primitives.sh')))) {
    out.push(`${r.id} ${r.message}${r.owners ? ` [${r.owners}]` : ''}`);
  }
  out.push('', '# Conventions (scripts/check-conventions.ts)');
  for (const r of conventionRules(read(join(root, 'scripts', 'check-conventions.ts')))) {
    out.push(`${r.id} ${r.text}`);
  }
  out.push('', '# Library per concern family (scripts/dedup/families.ts)');
  for (const f of FAMILIES) {
    const libs = [f.lib?.ts && `ts ${f.lib.ts}`, f.lib?.go && `go ${f.lib.go}`].filter(Boolean);
    if (libs.length > 0) out.push(`${f.id}: ${libs.join(', ')}`);
  }
  out.push(
    '',
    '# Workbench behaviour modules (packages/workbench/src/behaviour)',
    ...behaviourExports(root),
  );
  console.log(out.join('\n'));
  return 0;
}

if (import.meta.main) process.exit(main());
