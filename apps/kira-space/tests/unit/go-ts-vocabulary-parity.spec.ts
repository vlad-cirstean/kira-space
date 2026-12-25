import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { SPACE_RENDERABLE_TAB_KINDS } from '../../frontend/src/state/tabDomain';
import * as copied from '../support/appConstants';

/**
 * Pulls every `"key": true` entry from a Go `map[string]bool{...}` literal; not a full Go parser.
 */
function extractGoStringSet(source: string, varName: string): Set<string> {
  const header = new RegExp(`var\\s+${varName}\\s*=\\s*map\\[string\\]bool\\{`);
  const headerMatch = header.exec(source);
  if (!headerMatch) {
    throw new Error(`could not find "var ${varName} = map[string]bool{" in the Go source`);
  }
  const bodyStart = headerMatch.index + headerMatch[0].length;
  const bodyEnd = source.indexOf('}', bodyStart);
  if (bodyEnd < 0) throw new Error(`unterminated "${varName}" map literal`);
  const body = source.slice(bodyStart, bodyEnd);
  return new Set([...body.matchAll(/"([^"]+)":\s*true/g)].map((m) => m[1]));
}

describe('Go/TS tab-kind vocabulary parity (P103 Part 2 §5.1)', () => {
  test('model.spaceTabKinds (Go) matches SPACE_RENDERABLE_TAB_KINDS (TS)', () => {
    const source = readFileSync(
      resolve(import.meta.dir, '../../internal/storage/model/tabs.go'),
      'utf8',
    );
    const goKinds = extractGoStringSet(source, 'spaceTabKinds');
    expect(goKinds).toEqual(new Set(SPACE_RENDERABLE_TAB_KINDS));
  });
});

const CRATES = resolve(import.meta.dir, '../../../kira-space-gpui/crates');

function rust(file: string): string {
  return readFileSync(join(CRATES, file), 'utf8');
}

function capture(source: string, pattern: RegExp): string {
  const found = pattern.exec(source);
  if (!found) throw new Error(`no match for ${pattern}`);
  return found[1];
}

/** Every `const <name>: &str` a crate declares, which is each of its tab kinds. */
function kindsOf(crate: string, names: string): string[] {
  const declared = new RegExp(`const (?:${names}): &str = "([^"]+)";`, 'g');
  return [...new Bun.Glob('**/*.rs').scanSync(join(CRATES, crate, 'src'))].flatMap((file) =>
    [...rust(join(crate, 'src', file)).matchAll(declared)].map((m) => m[1]),
  );
}

function modulesOf(crate: string): Set<string> {
  return new Set(
    [...new Bun.Glob('**/*.rs').scanSync(join(CRATES, crate, 'src'))].flatMap((file) =>
      [
        ...rust(join(crate, 'src', file)).matchAll(
          /fn module\(&self\)[^{]*\{\s*Some\("([^"]+)"\)/g,
        ),
      ].map((m) => m[1]),
    ),
  );
}

describe('constants the specs copy match their Rust twins', () => {
  test('CELL_DISPLAY_CHARS is DRAWN_CHARS', () => {
    const value = capture(rust('kira-grid/src/view.rs'), /const DRAWN_CHARS: usize = ([\d_]+);/);
    expect(copied.CELL_DISPLAY_CHARS).toBe(Number(value.replaceAll('_', '')));
  });

  test('AUTO_REFRESH_COALESCE_MS is REFRESH_COALESCE', () => {
    const value = capture(
      rust('kira-git-state/src/graph_view.rs'),
      /const REFRESH_COALESCE: Duration = Duration::from_millis\((\d+)\);/,
    );
    expect(copied.AUTO_REFRESH_COALESCE_MS).toBe(Number(value));
  });

  test('SPACE_RENDERABLE_TAB_KINDS is SPACE_KINDS', () => {
    const source = rust('kira-core/src/tabs/kinds.rs');
    const names = capture(source, /const SPACE_KINDS: \[&str; \d+\] = \[([^\]]+)\];/);
    const kinds = names
      .split(',')
      .map((name) => name.trim())
      .filter(Boolean)
      .map((name) => capture(source, new RegExp(`const ${name}: &str = "([^"]+)";`)));
    expect(kinds).toEqual([...copied.SPACE_RENDERABLE_TAB_KINDS]);
  });

  test('STUDIO_TAB_KIND_MODE is what kira-data and kira-api register', () => {
    expect(modulesOf('kira-data')).toEqual(new Set(['studio']));
    expect(modulesOf('kira-api')).toEqual(new Set(['api']));
    const registered = [
      ...kindsOf('kira-data', 'KIND').map((kind) => [kind, 'studio']),
      ...kindsOf('kira-api', 'KIND|HTTP|GRPC').map((kind) => [kind, 'api']),
    ];
    expect(Object.fromEntries(registered)).toEqual(copied.STUDIO_TAB_KIND_MODE);
  });
});
