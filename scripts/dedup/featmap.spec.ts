import { describe, expect, test } from 'bun:test';
import { compare, docHash, type FeatRow, type ModRow } from './featmap';
import type { LiveModule } from './featscan';

const live = (dir: string, doc = '', lang: 'go' | 'ts' = 'go'): LiveModule => ({
  dir,
  lang,
  files: [`${dir}/x.go`],
  doc,
});
const row = (dir: string, doc: string, resp = doc === '' ? '?' : '-'): ModRow => ({
  dir,
  lang: 'go',
  doc12: docHash(doc),
  resp,
});
const feat = (over: Partial<FeatRow>): FeatRow => ({
  id: 'f',
  status: 'seam',
  seam: '-',
  family: '-',
  impl: '-',
  name: 'n',
  contract: 'c',
  ...over,
});
const none = new Set<string>();

describe('featmap compare', () => {
  test('fresh map has no problems', () => {
    const c = compare(
      [row('a', 'Package a does x.')],
      [live('a', 'Package a does x.')],
      [feat({ seam: 'a' })],
      none,
    );
    expect(c.problems).toEqual([]);
    expect(c.left).toEqual([]);
  });

  test('unique move carries resp and rewrites the seam dir', () => {
    const doc = 'Package b does y.';
    const c = compare(
      [row('old/b', doc), row('old/c', '', 'author text')],
      [live('new/b', doc), live('old/c')],
      [feat({ seam: 'old/b|old/c' })],
      none,
    );
    expect(c.moves).toEqual([{ from: 'old/b', to: 'new/b' }]);
    expect(c.next.features[0].seam).toBe('new/b|old/c');
    expect(c.next.modules.find((m) => m.dir === 'old/c')?.resp).toBe('author text');
    expect(c.left).toEqual([]);
  });

  test('equal doc hashes on two removed rows pair nothing and the feature row breaks', () => {
    const doc = 'Package d does z.';
    const c = compare(
      [row('a', doc), row('b', doc)],
      [live('c', doc)],
      [feat({ seam: 'a' })],
      none,
    );
    expect(c.moves).toEqual([]);
    expect(c.left.some((p) => p.startsWith('C7') && p.includes('a'))).toBe(true);
  });

  test('added module without doc gets ! until resp is set', () => {
    const c = compare([], [live('n')], [], none);
    expect(c.next.modules).toEqual([{ dir: 'n', lang: 'go', doc12: '-', resp: '!' }]);
    expect(c.left.some((p) => p.startsWith('C6'))).toBe(true);
    const set = [{ ...c.next.modules[0], resp: 'does a thing' }];
    expect(compare(set, [live('n')], [], none).problems).toEqual([]);
  });

  test('family with a live owner and no feature row is a C8 problem', () => {
    const c = compare(
      [row('internal/shell', 'Package shell runs.')],
      [live('internal/shell', 'Package shell runs.')],
      [],
      new Set(['spawn']),
    );
    expect(c.problems.some((p) => p.startsWith('C8') && p.includes('spawn'))).toBe(true);
  });
});
