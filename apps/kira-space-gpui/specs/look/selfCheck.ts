// The compare against itself: each way a screen can differ, seeded, must be found and nothing
// else; each thing that only looks different must not be. The same seeds go through the text of a
// baseline, which must lose nothing the compare reads. A small page proves the DOM walk. The host's
// record has its own tests in `kira-testhost`.

import { webkit } from '@playwright/test';
import type { MarkNode, TextNode } from '@workbench/testing/ui/driver/host.ts';
import { webTree } from '@workbench/testing/ui/lookTree.ts';
import type { Accepted } from './accepted';
import { against, changed, hold, printDump } from './baseline';
import { compareTrees, type Finding } from './pairs';
import { judge } from './report';
import { type Dump, reduce } from './tree';

const box = (x: number, y: number, w = 80, h = 20) => ({ x, y, w, h });

const mark = (testid: string, at: MarkNode['box'], more: Partial<MarkNode> = {}): MarkNode => ({
  n: 0,
  testid,
  box: at,
  clip: at,
  children: [],
  ...more,
});

const text = (value: string, x: number, y: number, more: Partial<TextNode> = {}): TextNode => ({
  text: value,
  box: box(x, y, 40, 16),
  clip: box(x, y, 40, 16),
  runs: [{ start: 0, end: value.length, color: '#cccccc' }],
  font: { size: 13, weight: 400, family: 'Inter' },
  ...more,
});

const sample = (): Dump => ({
  state: 'self',
  base: '#101010',
  tree: mark('panel', box(0, 0, 400, 200), {
    background: '#202020',
    children: [
      mark('row', box(0, 0), {
        background: '#303030',
        children: [
          text('Save', 8, 2, {
            runs: [
              { start: 0, end: 2, color: '#ff0000' },
              { start: 2, end: 4, color: '#cccccc' },
            ],
          }),
        ],
      }),
      mark('button', box(0, 30), {
        radius: 4,
        borders: { top: { width: 1, color: '#444444' } },
        children: [text('WHERE', 8, 32)],
      }),
      mark('rule', box(0, 60, 80, 1), { background: '#444444' }),
      mark('icon', box(0, 70, 16, 16), { attrs: { 'data-icon': 'add' }, ink: '#cccccc' }),
      mark('record', box(200, 0), { attrs: { 'data-row': '0' }, background: '#303030' }),
      mark('record', box(200, 20), { attrs: { 'data-row': '1' }, background: '#404040' }),
      mark('a', box(100, 100, 100, 80), {
        children: [
          mark('b', box(100, 100, 100, 70), {
            children: [mark('c', box(100, 100, 100, 60), { children: [mark('d', box(100, 100))] })],
          }),
        ],
      }),
    ],
  }),
});

const child = (tree: MarkNode, id: string): MarkNode => {
  const found = tree.children?.find((c): c is MarkNode => 'n' in c && c.testid === id);
  if (!found) throw new Error(`no ${id} in the sample`);
  return found;
};
const line = (tree: MarkNode, id: string): TextNode => child(tree, id).children?.[0] as TextNode;
const move = (node: MarkNode | TextNode, dx: number) => {
  node.box = { ...node.box, x: node.box.x + dx };
  if (node.clip) node.clip = { ...node.clip, x: node.clip.x + dx };
};

/** `props` is every property found, sorted, one entry per finding unless `once`. */
const SEEDS: Record<string, { props: string[]; seed: (tree: MarkNode) => void }> = {
  'a wrong colour': {
    props: ['background'],
    seed: (tree) => {
      child(tree, 'row').background = '#203020';
    },
  },
  'a region that paints nothing': {
    props: ['background'],
    seed: (tree) => {
      tree.background = undefined;
    },
  },
  'a 2 px shift': {
    props: ['x'],
    seed: (tree) => move(child(tree, 'rule'), 2),
  },
  'a missing node': {
    props: ['present'],
    seed: (tree) => {
      tree.children?.splice(2, 1);
    },
  },
  'a wrapper on one side': {
    props: ['background', 'present'],
    seed: (tree) => {
      const row = child(tree, 'row');
      row.background = '#203020';
      tree.children?.splice(0, 1, mark('wrap', row.box, { children: [row] }));
    },
  },
  'a wrong string': {
    props: ['text string'],
    seed: (tree) => {
      line(tree, 'row').text = 'Sove';
    },
  },
  'a missing text': {
    props: ['text'],
    seed: (tree) => {
      child(tree, 'row').children = [];
    },
  },
  'two unrelated strings': {
    props: ['text', 'text'],
    seed: (tree) => {
      const other = line(tree, 'row');
      other.text = 'table';
      move(other, 200);
    },
  },
  'swapped run colours': {
    props: ['text colour', 'text colour'],
    seed: (tree) => {
      line(tree, 'row').runs = [
        { start: 0, end: 2, color: '#cccccc' },
        { start: 2, end: 4, color: '#ff0000' },
      ];
    },
  },
  'a bold part': {
    props: ['text weight'],
    seed: (tree) => {
      line(tree, 'row').runs = [
        { start: 0, end: 2, color: '#ff0000' },
        { start: 2, end: 4, color: '#cccccc', weight: 700 },
      ];
    },
  },
  'a cut text': {
    props: ['text truncated'],
    seed: (tree) => {
      line(tree, 'row').truncated = true;
    },
  },
  'a wrong icon': {
    props: ['icon'],
    seed: (tree) => {
      child(tree, 'icon').attrs = { 'data-icon': 'trash' };
    },
  },
  'a clipped sliver': {
    props: ['visible h'],
    seed: (tree) => {
      const row = child(tree, 'button');
      row.clip = { ...row.box, h: 3 };
    },
  },
  'a 2 px border for 1 px': {
    props: ['border top width'],
    seed: (tree) => {
      child(tree, 'button').borders = { top: { width: 2, color: '#444444' } };
    },
  },
  'a 2 px rule for 1 px': {
    props: ['h'],
    seed: (tree) => {
      const rule = child(tree, 'rule');
      rule.box = { ...rule.box, h: 2 };
      rule.clip = rule.box;
    },
  },
  'a square corner': {
    props: ['radius', 'radius', 'radius', 'radius'],
    seed: (tree) => {
      child(tree, 'button').radius = undefined;
    },
  },
  'a faded node': {
    props: ['opacity'],
    seed: (tree) => {
      child(tree, 'icon').opacity = 0.5;
    },
  },
  'a shift that adds up': {
    props: ['drift x'],
    // Each level one px further off its parent, so no level differs by more than the tolerance.
    seed: (tree) => {
      let node = child(tree, 'a');
      move(node, 1);
      for (const [depth, id] of ['b', 'c', 'd'].entries()) {
        node = child(node, id);
        move(node, depth + 2);
      }
    },
  },
  'rows in another order': {
    props: [],
    seed: (tree) => {
      tree.children?.reverse();
    },
  },
  'what is not drawn': {
    props: [],
    seed: (tree) => {
      tree.children?.push(mark('menu', box(0, 90), { opacity: 0 }));
    },
  },
  'a masked node': {
    props: [],
    seed: (tree) => {
      const rule = child(tree, 'rule');
      rule.masked = true;
      rule.box = { ...rule.box, w: 40 };
    },
  },
  'one step of rounding in a blend': {
    props: [],
    seed: (tree) => {
      // Over #202020 this is #313131, one step off the #303030 of the other side.
      child(tree, 'row').background = '#41414180';
    },
  },
};

const found = (seed?: (tree: MarkNode) => void): Finding[] => {
  const other = sample();
  seed?.(other.tree);
  return compareTrees('self', reduce(sample()).root, reduce(other).root).findings;
};

function seeds(failures: string[]): void {
  const clean = found();
  if (clean.length > 0) failures.push(`equal trees differ: ${JSON.stringify(clean)}`);
  for (const [name, { props, seed }] of Object.entries(SEEDS)) {
    const got = found(seed)
      .map((finding) => finding.prop)
      .sort();
    if (got.join() !== [...props].sort().join()) failures.push(`${name}: found [${got}]`);
  }
}

function accepted(failures: string[]): void {
  const finding = (prop: string, web: number, gpui: number): Finding => ({
    state: 'self',
    testid: 'row',
    attrs: {},
    prop,
    web,
    gpui,
  });
  const rows: Accepted[] = [
    { testid: /^row$/, prop: /^w$/, within: 3, reason: 'bounded' },
    { testid: /^row$/, prop: /^w$/, within: 9, reason: 'the same node, a wider bound' },
    { testid: /^gone$/, prop: /^h$/, reason: 'matches nothing' },
  ];
  const findings = [finding('w', 10, 12), finding('w', 10, 30)];
  const judged = judge(findings, ['self'], true, rows);
  if (judged.accepted.length !== 1 || judged.failed.length !== 1)
    failures.push(`a bound: ${judged.accepted.length} accepted, ${judged.failed.length} failed`);
  if (judged.dead.length !== 1 || judged.dead[0]?.testid?.source !== '^gone$')
    failures.push(`dead rows: ${judged.dead.map((row) => row.reason)}`);
  if (judge(findings, ['self'], false, rows).dead.length !== 0)
    failures.push('a partial run called a row dead');
  const lone = (web: 'yes' | 'no'): Finding => ({
    state: 'self',
    testid: 'box',
    attrs: {},
    prop: 'present',
    web,
    gpui: web === 'yes' ? 'no' : 'yes',
  });
  const mirrored: Accepted[] = [
    { testid: /^box$/, prop: /^present$/, mirrored: true, reason: 'nested on one side' },
  ];
  const paired = judge([lone('yes'), lone('no')], ['self'], true, mirrored);
  const missing = judge([lone('yes')], ['self'], true, mirrored);
  if (paired.failed.length !== 0 || missing.failed.length !== 1)
    failures.push(`mirrored: ${paired.failed.length} and ${missing.failed.length} failed`);
}

/** Two dumps, one committed as text: each seed must still be found, and an equal one must not. */
function baselines(failures: string[]): void {
  const committed = printDump(sample());
  const propsOf = (seed?: (tree: MarkNode) => void): string[] => {
    const now = sample();
    seed?.(now.tree);
    return against(committed, now)
      .findings.map((finding) => finding.prop)
      .sort();
  };
  if (propsOf().length > 0) failures.push(`baseline: an equal dump differs: [${propsOf()}]`);
  for (const [name, { props, seed }] of Object.entries(SEEDS)) {
    const got = propsOf(seed);
    if (got.join() !== [...props].sort().join()) failures.push(`baseline, ${name}: found [${got}]`);
  }
}

/** Two runs, as `--before` holds them: an equal state passes, a seeded one and a state only one
 * run drew fail, naming what changed. */
async function beforeAfter(failures: string[]): Promise<void> {
  const run = async (states: string[], seed?: (tree: MarkNode) => void) => {
    const said: string[] = [];
    const now = sample();
    seed?.(now.tree);
    const failed = await hold({
      states,
      left: async (state) => (state === 'self' ? changed(sample()) : null),
      right: async () => now,
      labels: ['before', 'after'],
      shown: Number.POSITIVE_INFINITY,
      out: (line) => said.push(line),
      title: 'self',
    });
    return { failed, said: said.join('\n') };
  };
  if ((await run(['self'])).failed) failures.push('before and after: an equal run fails');
  const seeded = await run(['self'], SEEDS['a wrong colour']?.seed);
  if (!seeded.failed || !seeded.said.includes('row background: before #303030, after #203020'))
    failures.push(`before and after, a wrong colour: ${seeded.said}`);
  const added = await run(['added']);
  if (!added.failed || !added.said.includes('no before dump: added'))
    failures.push(`before and after, a new state: ${added.said}`);
}

const PAGE = `<body style="margin:0;background:#101010"><div data-testid="root" style="background:#202020;width:300px">
<div style="text-transform:uppercase">Connections</div>
<div style="background:rgb(255,0,0)"><span data-testid="inner">veiled</span></div>
<input data-testid="field" placeholder="Filter" style="display:block">
<input value="typed">
<button data-testid="hover" style="opacity:0">x</button>
</div></body>`;

async function walk(failures: string[]): Promise<void> {
  const browser = await webkit.launch();
  try {
    const page = await browser.newPage();
    await page.setContent(PAGE);
    const { base, tree, unnamed } = await webTree(page.locator('[data-testid="root"]'), []);
    const all = JSON.stringify(tree);
    const marks = (tree.children ?? []).filter((c): c is MarkNode => 'n' in c);
    const inner = marks.find((m) => m.testid === 'inner');
    const field = marks.find((m) => m.testid === 'field');
    const expect: [string, boolean][] = [
      ['the colour behind the region', base === '#101010'],
      ['the region keeps its own fill', tree.background === '#202020'],
      ['text-transform', all.includes('"CONNECTIONS"')],
      ['a placeholder', !!field?.children?.some((c) => 'field' in c && c.text === 'Filter')],
      ['a typed value', all.includes('"typed"')],
      ['the fill of an unnamed wrapper', inner?.veil?.[0] === '#ff0000'],
      ['an unnamed fill is listed', unnamed.some((name) => name.includes('background'))],
      ['a faded-out mark is left out', !marks.some((m) => m.testid === 'hover')],
    ];
    for (const [name, held] of expect) if (!held) failures.push(`DOM walk: ${name}`);
  } finally {
    await browser.close();
  }
}

export async function selfCheck(): Promise<string[]> {
  const failures: string[] = [];
  seeds(failures);
  baselines(failures);
  accepted(failures);
  await beforeAfter(failures);
  await walk(failures);
  return failures;
}
