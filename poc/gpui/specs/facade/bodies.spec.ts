import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

const ORIGINAL = `${__dirname}/../../../../apps/kira-space/tests/ui/studio/slick-grid.spec.ts`;
const COPY = `${__dirname}/slick-grid.spec.ts`;
const BLOCKS: [string, string][] = [
  ['function rightViewport(', '\n}\n'],
  ["test('P182 — the wheel over the gutter scrolls the grid'", '\n});\n'],
  ["test('P182 — keyboard navigation past the right edge", '\n});\n'],
];

const block = (file: string, start: string, end: string): string => {
  const source = readFileSync(file, 'utf8');
  const from = source.indexOf(start);
  const to = source.indexOf(end, from);
  if (from < 0 || to < 0) throw new Error(`${file}: no block ${start}`);
  return source.slice(from, to + end.length);
};

test('the copied bodies equal the originals', () => {
  for (const [start, end] of BLOCKS) {
    expect(block(COPY, start, end)).toBe(block(ORIGINAL, start, end));
  }
});
