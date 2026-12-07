import { describe, expect, test } from 'bun:test';
import { finalize, type Raw } from './featarm';
import type { Module, Scan } from './featscan';

const mod = (dir: string, over: Partial<Module> = {}): Module => ({
  dir,
  lang: 'go',
  files: [`${dir}/a.go`],
  lines: 100,
  doc: '',
  exports: [],
  caps: [],
  imports: new Map(),
  owns: [],
  adopts: [],
  uOwner: [],
  ...over,
});

const scanOf = (mods: Module[]): Scan => ({
  label: 'test',
  modules: new Map(mods.map((m) => [m.dir, m])),
  fileModule: new Map(),
});

const raw = (signal: string, packages: string[], over: Partial<Raw> = {}): Raw => ({
  signal,
  lang: 'go',
  packages,
  ...over,
});

describe('finalize', () => {
  const dirs = ['a', 'b', 'c', 'd', 'e'];

  test('merges overlapping sets, keeps both signals', () => {
    const scan = scanOf(dirs.map((d) => mod(d)));
    const pool = finalize(
      scan,
      [raw('s3 x', ['a', 'b', 'c', 'd']), raw('s2 y', ['a', 'b', 'c'])],
      null,
    );
    expect(pool.candidates).toHaveLength(1);
    expect(pool.candidates[0].signals).toEqual(['s3 x', 's2 y']);
  });

  test('drops a set whose members all adopt a seamed family', () => {
    const scan = scanOf(dirs.map((d) => mod(d, { adopts: ['file-watch'] })));
    const pool = finalize(
      scan,
      [raw('s1 import fsnotify', ['a', 'b', 'c'], { caps: ['github.com/fsnotify/fsnotify'] })],
      null,
    );
    expect(pool.candidates).toHaveLength(0);
    expect(pool.guarded[0].family).toBe('file-watch');
  });

  test('keeps the set when one member hand-rolls', () => {
    const scan = scanOf([
      mod('a', { adopts: ['file-watch'] }),
      mod('b'),
      mod('c', { owns: ['file-watch'] }),
    ]);
    const pool = finalize(
      scan,
      [raw('s1 import fsnotify', ['a', 'b', 'c'], { caps: ['github.com/fsnotify/fsnotify'] })],
      null,
    );
    expect(pool.candidates).toHaveLength(1);
  });

  test('drops consumers of one member seam', () => {
    const uses = new Map([['a', 1]]);
    const scan = scanOf([mod('a'), mod('b', { imports: uses }), mod('c', { imports: uses })]);
    const pool = finalize(scan, [raw('s3 x', ['a', 'b', 'c'])], null);
    expect(pool.candidates).toHaveLength(0);
    expect(pool.consumers[0].seam).toBe('a');
  });
});
