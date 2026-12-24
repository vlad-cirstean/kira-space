// The compare against itself: a seeded wrong colour, a 2 px shift and a missing node must each be
// found, and nothing else.

import type { MarkNode } from '@workbench/testing/ui/driver/host.ts';
import { compareTrees } from './pairs';
import { type Dump, reduce } from './tree';

const box = (x: number, y: number) => ({ x, y, w: 80, h: 20 });

const mark = (testid: string, x: number, y: number, children: MarkNode['children'] = []) => ({
  n: 0,
  testid,
  box: box(x, y),
  clip: box(x, y),
  background: '#202020',
  children,
});

const sample = (): Dump => ({
  state: 'self',
  tree: mark('panel', 0, 0, [
    mark('row', 0, 0, [
      {
        text: 'Save',
        box: box(8, 2),
        clip: box(8, 2),
        runs: [{ start: 0, end: 4, color: '#cccccc' }],
      },
    ]),
    mark('button', 0, 30),
  ]),
});

const SEEDS: Record<string, { prop: string; seed: (tree: MarkNode) => void }> = {
  'a wrong colour': {
    prop: 'background',
    seed: (tree) => {
      (tree.children?.[1] as MarkNode).background = '#203020';
    },
  },
  'a 2 px shift': {
    prop: 'x',
    seed: (tree) => {
      const moved = tree.children?.[1] as MarkNode;
      moved.box.x += 2;
    },
  },
  'a missing node': {
    prop: 'present',
    seed: (tree) => {
      tree.children?.splice(1, 1);
    },
  },
};

const found = (seed?: (tree: MarkNode) => void) => {
  const other = sample();
  seed?.(other.tree);
  return compareTrees('self', reduce(sample(), '#000000'), reduce(other, '#000000'));
};

export function selfCheck(): string[] {
  const failures: string[] = [];
  const clean = found();
  if (clean.length > 0) failures.push(`equal trees differ: ${JSON.stringify(clean)}`);
  for (const [name, { prop, seed }] of Object.entries(SEEDS)) {
    const props = found(seed).map((finding) => finding.prop);
    if (props.length !== 1 || props[0] !== prop) failures.push(`${name}: found [${props}]`);
  }
  return failures;
}
