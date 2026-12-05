import { describe, expect, test } from 'bun:test';
import type { SkeletonUnit } from './skeleton';
import { bodyHash, compareSnapshots, keyUnits, type Snapshot } from './stale';

const unit = (name: string, line: number, end: number): SkeletonUnit => ({
  id: '',
  file: 'a.ts',
  line,
  end,
  kind: 'function',
  name,
});

const snap = (
  blob: string,
  units: Record<string, string>,
): { blob: string; units: Record<string, string> } => ({
  blob,
  units,
});

describe('keyUnits', () => {
  test('repeated names get ~n by order, never by line', () => {
    const lines = ['function f() {', '}', 'function f() {', '  x', '}'];
    const keys = keyUnits([unit('f', 1, 2), unit('f', 3, 5)], lines).map((k) => k.key);
    expect(keys).toEqual(['a.ts#f~1', 'a.ts#f~2']);
  });
  test('line shift without change keeps key and hash', () => {
    const a = keyUnits([unit('f', 1, 2)], ['function f() {', '}']);
    const b = keyUnits([unit('f', 3, 4)], ['', '', 'function f() {', '}']);
    expect(b[0].key).toBe(a[0].key);
    expect(b[0].hash).toBe(a[0].hash);
  });
  test('whitespace-only edit keeps the hash, a body edit changes it', () => {
    const h = (l: string[]) => bodyHash(l, 1, l.length);
    expect(h(['function f() {', '  return 1;', '}'])).toBe(
      h(['function f()  {', '', '\treturn 1;', '}']),
    );
    expect(h(['function f() {', '  return 1;', '}'])).not.toBe(
      h(['function f() {', '  return 2;', '}']),
    );
  });
});

describe('compareSnapshots', () => {
  const old: Snapshot = {
    'a.ts': snap('b1', { 'a.ts#f~1': 'h1', 'a.ts#g~1': 'h2' }),
    'b.ts': snap('b2', { 'b.ts#k~1': 'h3' }),
  };
  test('body change, unit deleted and unit added', () => {
    const next: Snapshot = {
      'a.ts': snap('b9', { 'a.ts#f~1': 'hX', 'a.ts#n~1': 'h4' }),
      'b.ts': old['b.ts'],
    };
    expect(compareSnapshots(old, next)).toEqual({
      changed: ['a.ts#f~1'],
      added: ['a.ts#n~1'],
      removed: ['a.ts#g~1'],
      moved: [],
    });
  });
  test('file moved with equal blob carries rows over', () => {
    const next: Snapshot = { 'a.ts': old['a.ts'], 'c/b.ts': snap('b2', { 'c/b.ts#k~1': 'h3' }) };
    expect(compareSnapshots(old, next)).toEqual({
      changed: [],
      added: [],
      removed: [],
      moved: ['c/b.ts#k~1'],
    });
  });
  test('deleted file removes all its units', () => {
    const next: Snapshot = { 'a.ts': old['a.ts'] };
    expect(compareSnapshots(old, next).removed).toEqual(['b.ts#k~1']);
  });
});
