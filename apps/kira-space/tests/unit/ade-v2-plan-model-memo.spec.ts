import { describe, expect, test } from 'bun:test';
import { reuseModels } from '../../frontend/src/ade/v2/plan/planModelMemo';

// Cache invalidation across interacting inputs: unchanged cards keep identity.

interface Card {
  id: string;
  title: string;
  rows: { id: string; tag: string }[];
}

const card = (id: string, title = id, tag = 'open'): Card => ({
  id,
  title,
  rows: [{ id: `${id}-r`, tag }],
});

describe('reuseModels', () => {
  test('an equal rebuild keeps the previous object', () => {
    const first = reuseModels(new Map(), ['a', 'b'], (id) => card(id));
    const second = reuseModels(first, ['a', 'b'], (id) => card(id));
    expect(second.get('a')).toBe(first.get('a') as Card);
    expect(second.get('b')).toBe(first.get('b') as Card);
  });

  test('a changed field replaces only that card and shares its untouched parts', () => {
    const first = reuseModels(new Map(), ['a', 'b'], (id) => card(id));
    const second = reuseModels(first, ['a', 'b'], (id) => card(id, id === 'a' ? 'renamed' : id));
    expect(second.get('b')).toBe(first.get('b') as Card);
    expect(second.get('a')).not.toBe(first.get('a') as Card);
    expect(second.get('a')?.title).toBe('renamed');
    expect(second.get('a')?.rows).toBe((first.get('a') as Card).rows);
  });

  test('a nested change rebuilds that card alone', () => {
    const first = reuseModels(new Map(), ['a', 'b'], (id) => card(id));
    const second = reuseModels(first, ['a', 'b'], (id) =>
      card(id, id, id === 'b' ? 'merged' : 'open'),
    );
    expect(second.get('a')).toBe(first.get('a') as Card);
    expect(second.get('b')?.rows[0]?.tag).toBe('merged');
  });

  test('an id no longer listed or built drops out', () => {
    const first = reuseModels(new Map(), ['a', 'b'], (id) => card(id));
    const second = reuseModels(first, ['a', 'b', 'c'], (id) => (id === 'b' ? null : card(id)));
    expect([...second.keys()]).toEqual(['a', 'c']);
  });
});
