import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

// GitService rides the git stream wire, so it has no entries.
const STREAM_WIRE_SERVICES = new Set(['GitService']);
// genwire writes one `Method::new` per bound method and `genwire -check` holds the file current.
const METHOD_TABLE = join(
  import.meta.dir,
  '../../../kira-space-gpui/crates/kira-wire/src/generated/bridge.rs',
);

// Read as text: the module pulls in the Playwright-only `@workbench/testing` alias, which bun does
// not resolve.
function mappedMethods(file: string): Set<string> {
  const source = readFileSync(join(import.meta.dir, file), 'utf8');
  const start = source.indexOf('const FQN_SUFFIX_BY_IPC_KEY');
  const end = source.indexOf('\n};', start);
  return new Set(
    [...source.slice(start, end).matchAll(/: '([A-Za-z]+Service\.[A-Za-z]+)'/g)].map((m) => m[1]),
  );
}

function boundMethods(): Set<string> {
  const source = readFileSync(METHOD_TABLE, 'utf8');
  return new Set(
    [...source.matchAll(/Method::new\(\s*"([A-Za-z0-9]+Service\.[A-Za-z0-9]+)"/g)].map((m) => m[1]),
  );
}

describe('mockRuntime FQN table matches the bound methods', () => {
  const bound = boundMethods();
  const mapped = mappedMethods('../ui/support/mockRuntime.ts');

  test('the method table is read', () => {
    expect(bound.size).toBeGreaterThan(0);
  });

  test.each([
    [
      'every bound method is mapped',
      [...bound].filter((fqn) => !STREAM_WIRE_SERVICES.has(fqn.split('.')[0]) && !mapped.has(fqn)),
    ],
    ['every mapped method is bound', [...mapped].filter((fqn) => !bound.has(fqn))],
  ])('%s', (_name, missing) => {
    expect(missing.sort()).toEqual([]);
  });
});
