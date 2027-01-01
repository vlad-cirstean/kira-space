#!/usr/bin/env bun
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { checkCatalog, flattenCatalog, type UsedKeys } from './catalogRules';

const REPO_ROOT = join(import.meta.dir, '..', '..');
const CATALOG = join(REPO_ROOT, 'packages/theme/src/i18n/en.json');
const UNUSED_SCAN = ['apps', 'packages', 'internal'];
// `vendor` holds the expanded library crates, which cargo.sh rewrites while checks run.
const SKIP_DIR =
  /(?:^|\/)(?:node_modules|dist|dist-test|\.git|target|vendor|tests?|testing)(?:\/|$)/;
const SKIP_FILE = /(?:\.spec\.ts|\.test\.ts|_test\.go|\.d\.ts|\.check\.ts)$/;
const KEY_LITERAL = /["'`]([a-z][a-zA-Z0-9]*(?:\.[a-zA-Z0-9]+){2,5})["'`]/g;
const KEY_PREFIX = /`([a-z][a-zA-Z0-9]*(?:\.[a-zA-Z0-9]+)*\.)\$\{/g;

// Rust builds a key with `format!`, so the prefix ends at its first `{`.
const RUST_PREFIX = /"([a-z][a-zA-Z0-9]*(?:\.[a-zA-Z0-9]+)*\.)\{/g;

const SNAKE_BOUNDARY = /([a-z0-9])([A-Z])/g;

/** The Rust constant `kira-messages`'s build script writes for a key: module and name. */
function constantOf(key: string): { module: string; name: string } {
  const snake = (segment: string): string => segment.replace(SNAKE_BOUNDARY, '$1_$2').toLowerCase();
  const [top = '', ...rest] = key.split('.');
  return { module: snake(top), name: rest.map((s) => snake(s).toUpperCase()).join('_') };
}

/** Local name to catalog module for `use …catalog::git as dialog`, braced imports included. */
function rustAliases(text: string): Map<string, string> {
  const aliases = new Map<string, string>();
  for (const use of text.matchAll(/\bcatalog::(\{[^}]*\}|[^;{]+);/g)) {
    for (const m of (use[1] as string).matchAll(/\b([a-z][a-z0-9_]*) as ([a-z][a-z0-9_]*)\b/g)) {
      aliases.set(m[2] as string, m[1] as string);
    }
  }
  return aliases;
}

/** The struct `kira-messages` writes for a `backend.*` message with placeholders. */
function structOf(key: string): string {
  return key
    .split('.')
    .slice(1)
    .map((s) => s.charAt(0).toUpperCase() + s.slice(1))
    .join('');
}

// A backend text is named as `backend::Name` or imported as `backend::{Name, Other}`.
function backendTexts(
  text: string,
  byStruct: ReadonlyMap<string, string>,
  into: Set<string>,
): void {
  for (const m of text.matchAll(/\bbackend::(?:(\w+)|\{([^}]*)\})/g)) {
    for (const name of (m[1] ?? m[2] ?? '').split(',')) {
      const key = byStruct.get(name.trim());
      if (key) into.add(key);
    }
  }
}

// A Rust file names a constant as `module::NAME` or imports it as `module::{A, NAME}`.
function rustKeys(text: string, byConstant: ReadonlyMap<string, string>, into: Set<string>): void {
  const aliases = rustAliases(text);
  const moduleOf = (name: string | undefined): string => aliases.get(name ?? '') ?? name ?? '';
  for (const m of text.matchAll(/\b([a-z][a-z0-9_]*)::([A-Z][A-Z0-9_]*)\b/g)) {
    const key = byConstant.get(`${moduleOf(m[1])}::${m[2]}`);
    if (key) into.add(key);
  }
  // A macro that writes `module::$name` gets the constant as a bare argument.
  for (const macro of text.matchAll(/\b([a-z][a-z0-9_]*)::\$[a-z_]+\b/g)) {
    for (const m of text.matchAll(/\b[A-Z][A-Z0-9_]+\b/g)) {
      const key = byConstant.get(`${moduleOf(macro[1])}::${m[0]}`);
      if (key) into.add(key);
    }
  }
  for (const m of text.matchAll(/\b([a-z][a-z0-9_]*)::\{([^}]*)\}/g)) {
    for (const name of (m[2] as string).split(',')) {
      const key = byConstant.get(`${moduleOf(m[1])}::${name.trim()}`);
      if (key) into.add(key);
    }
  }
}

function collectUsed(keys: readonly string[]): UsedKeys {
  const literals = new Set<string>();
  const prefixes = new Set<string>();
  const byConstant = new Map<string, string>();
  const byStruct = new Map<string, string>();
  for (const key of keys) {
    const { module, name } = constantOf(key);
    byConstant.set(`${module}::${name}`, key);
    if (module === 'backend') byStruct.set(structOf(key), key);
  }
  for (const root of UNUSED_SCAN) {
    const base = join(REPO_ROOT, root);
    for (const rel of readdirSync(base, { recursive: true, encoding: 'utf8' })) {
      if (SKIP_DIR.test(rel) || SKIP_FILE.test(rel) || !/\.(?:vue|ts|go|rs)$/.test(rel)) continue;
      const text = readFileSync(join(base, rel), 'utf8');
      if (rel.endsWith('.rs')) {
        rustKeys(text, byConstant, literals);
        backendTexts(text, byStruct, literals);
        for (const m of text.matchAll(KEY_LITERAL)) literals.add(m[1] as string);
        for (const m of text.matchAll(RUST_PREFIX)) prefixes.add(m[1] as string);
        continue;
      }
      for (const m of text.matchAll(KEY_LITERAL)) literals.add(m[1] as string);
      for (const m of text.matchAll(KEY_PREFIX)) prefixes.add(m[1] as string);
    }
  }
  return { literals, prefixes: [...prefixes] };
}

function main(): number {
  const unused = process.argv.includes('--unused');
  const root: unknown = JSON.parse(readFileSync(CATALOG, 'utf8'));
  const keys = [...flattenCatalog(root).catalog.keys()];
  const violations = checkCatalog(root, unused ? { used: collectUsed(keys) } : {});
  violations.sort((a, b) => a.key.localeCompare(b.key) || a.rule.localeCompare(b.rule));
  for (const v of violations) console.error(`check-catalog: ${v.key}: ${v.rule} ${v.message}`);
  if (violations.length > 0) {
    console.error(`check-catalog: ${violations.length} violation(s)`);
    return 1;
  }
  return 0;
}

process.exit(main());
