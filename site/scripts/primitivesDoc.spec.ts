import { afterAll, beforeAll, describe, expect, test } from 'bun:test';
import { spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { checkPrimitives } from './primitivesDoc';

const FAMILIES = `export const FAMILIES = [
  {
    id: 'plain',
  },
  {
    id: 'guarded',
    lib: { go: /x/ },
  },
  {
    id: 'owned',
    go: { notIn: /y/ },
  },
];
`;

let root = '';
let goroot = '';

function write(rel: string, text: string): void {
  mkdirSync(join(root, rel, '..'), { recursive: true });
  writeFileSync(join(root, rel), text);
}

function table(...rows: string[]): string {
  return `# T\n\n| Functionality | Owner | Family | Extend when |\n|---|---|---|---|\n${rows.join('\n')}\n`;
}

function check(...rows: string[]): string[] {
  write('docs/architecture/primitives.md', table(...rows));
  return checkPrimitives(root, { goroot }).map((v) => `${v.rule}:${v.line}`);
}

beforeAll(() => {
  root = mkdtempSync(join(tmpdir(), 'primitives-'));
  goroot = join(root, 'goroot');
  mkdirSync(join(goroot, 'src', 'path', 'filepath'), { recursive: true });
  mkdirSync(join(root, 'internal', 'owner'), { recursive: true });
  write('internal/file.go', '');
  write(
    'go.mod',
    'module m\n\nrequire (\n\tgithub.com/a/b/v5 v5.0.3\n)\nrequire golang.org/x/sync v0.25.0\n',
  );
  write(
    'pkg/package.json',
    JSON.stringify({ dependencies: { 'lru-cache': '1' }, devDependencies: { '@scope/lib': '1' } }),
  );
  write('scripts/dedup/families.ts', FAMILIES);
  spawnSync('git', ['init', '-q'], { cwd: root });
  spawnSync('git', ['add', '-A'], { cwd: root });
});

afterAll(() => rmSync(root, { recursive: true, force: true }));

const full = [
  '| A | `internal/owner` | `guarded` | x |',
  '| B | `internal/file.go` | `owned` | x |',
];

describe('owners resolve', () => {
  test.each([
    ['dir', '`internal/owner`'],
    ['file', '`internal/file.go`'],
    ['go module prefix', '`lib:github.com/a/b/v5`, `lib:golang.org/x/sync/singleflight`'],
    ['npm dependency', '`lib:lru-cache`, `lib:@scope/lib`'],
    ['go stdlib', '`lib:path/filepath`'],
    ['js builtin', '`lib:Intl`'],
  ])('%s', (_, owner) => {
    expect(check(`| C | ${owner} | - | x |`, ...full)).toEqual([]);
  });

  test.each([
    ['dir', '`internal/gone`'],
    ['file', '`internal/gone.go`'],
    ['go module', '`lib:github.com/x/y`'],
    ['npm dependency', '`lib:left-pad`'],
    ['go stdlib', '`lib:path/nope`'],
    ['js builtin', '`lib:Nope`'],
  ])('missing %s', (_, owner) => {
    expect(check(`| C | ${owner} | - | x |`, ...full)).toEqual(['A2:5']);
  });
});

describe('shape and families', () => {
  test('unknown family', () => {
    expect(check('| C | `internal/owner` | `nope` | x |', ...full)).toEqual(['A3:5']);
  });

  test('guarded family without a row', () => {
    expect(check(full[0] as string)).toEqual(['A4:3']);
  });

  test('bad cells', () => {
    expect(
      check('| C | `internal/owner` | guarded | x |', '| D | internal/owner | - | x |', ...full),
    ).toEqual(['A1:5', 'A1:6']);
  });
});
