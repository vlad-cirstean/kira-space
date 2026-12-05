#!/usr/bin/env bun
/**
 * Index of the shared primitives the repo already guards, for planners and reviewers doing a reuse
 * search. Usage: bun run dup:primitives. Prints to stdout, never committed: generated from the
 * guards themselves (U rules, N rules, families, workbench behaviour exports) so it cannot drift.
 */
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { ROOT } from './config';
import { FAMILIES } from './families';

const UI_GUARDS = join(ROOT, 'scripts', 'check-ui-primitives.sh');
const CONVENTIONS = join(ROOT, 'scripts', 'check-conventions.ts');
const BEHAVIOUR = join(ROOT, 'packages', 'workbench', 'src', 'behaviour');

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

function behaviourExports(): string[] {
  return readdirSync(BEHAVIOUR)
    .filter((n) => n.endsWith('.ts') && !n.endsWith('.spec.ts'))
    .sort()
    .flatMap((n) => {
      const src = readFileSync(join(BEHAVIOUR, n), 'utf8');
      const names = [
        ...src.matchAll(/^export (?:async )?(?:function|const|class|interface|type) (\w+)/gm),
      ].map((m) => m[1]);
      return names.length > 0 ? [`${n.replace(/\.ts$/, '')}: ${names.join(', ')}`] : [];
    });
}

function main(): number {
  const out = [
    '# UI primitives (scripts/check-ui-primitives.sh): rule, rule message [owner files]',
  ];
  for (const r of uiRules(readFileSync(UI_GUARDS, 'utf8'))) {
    out.push(`${r.id} ${r.message}${r.owners ? ` [${r.owners}]` : ''}`);
  }
  out.push('', '# Conventions (scripts/check-conventions.ts)');
  for (const r of conventionRules(readFileSync(CONVENTIONS, 'utf8'))) {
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
    ...behaviourExports(),
  );
  console.log(out.join('\n'));
  return 0;
}

if (import.meta.main) process.exit(main());
