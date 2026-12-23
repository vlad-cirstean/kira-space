// Shared parts of the look compare: value and row shapes, the judge with its accepted differences,
// the markdown table and the side-by-side image. A case file only produces `Value`s.

import { DIR, TOLERANCE } from './paths';

export interface Value {
  state: string;
  node: string;
  prop: string;
  web: string | number | null;
  gpui: string | number | null;
}

export interface Row extends Value {
  delta: number | null;
  status: 'ok' | 'accepted' | 'FAIL';
  reason: string;
}

// Differences kept on purpose. Each has a reason; anything else fails the run.
export const ACCEPTED: { match: (v: Value) => boolean; reason: string }[] = [
  {
    match: (v) => v.node.endsWith(' PK') && v.prop.startsWith('text '),
    reason:
      'web keeps room right of the PK badge for the sort arrows; the GPUI grid has no sort, so the badge sits at the cell padding',
  },
  {
    match: (v) => v.node === 'grid-cell:0:col1' && v.prop === 'present',
    reason: 'web keeps the cell element under the open editor; GPUI swaps the cell for the editor',
  },
  {
    match: (v) =>
      v.state === 'console' &&
      v.prop === 'first token colour' &&
      v.web !== null &&
      ['#778899', '#ff1bff'].includes(String(v.web)),
    reason:
      'Monaco vs-dark defaults the app theme does not override (operators and join/in `#778899`, function names `#ff00ff`); GPUI keeps the app syntax tokens',
  },
  {
    match: (v) => v.state === 'console' && v.node === 'line 14' && v.prop === 'number colour',
    reason:
      'Monaco paints the active line number `#c6c6c6` (its default); GPUI paints it with `fg`',
  },
];

export const out = (text: string) => process.stdout.write(`${text}\n`);

export const run = async (cmd: string[], env: Record<string, string> = {}): Promise<string> => {
  const r = await Bun.$`${cmd}`
    .env({ ...process.env, ...env })
    .quiet()
    .nothrow();
  const text = r.stdout.toString() + r.stderr.toString();
  if (r.exitCode !== 0 && !cmd.includes('compare')) throw new Error(`${cmd.join(' ')}\n${text}`);
  return text;
};

export const hex = (css: string | null | undefined): string | null => {
  const m = css?.match(/rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)/);
  if (!m || Number(m[4] ?? 1) === 0) return null;
  return `#${[m[1], m[2], m[3]].map((v) => Number(v).toString(16).padStart(2, '0')).join('')}`;
};

export const judge = (v: Value): Row => {
  const num = typeof v.web === 'number' && typeof v.gpui === 'number';
  const delta = num ? Math.round(((v.gpui as number) - (v.web as number)) * 100) / 100 : null;
  const equal = num ? Math.abs(delta as number) <= TOLERANCE : v.web === v.gpui;
  if (equal) return { ...v, delta, status: 'ok', reason: '' };
  const accepted = ACCEPTED.find((a) => a.match(v));
  return accepted
    ? { ...v, delta, status: 'accepted', reason: accepted.reason }
    : { ...v, delta, status: 'FAIL', reason: '' };
};

export const table = (rows: Row[]): string => {
  const out = [
    '| state | node | property | web | GPUI | delta | status |',
    '|---|---|---|---|---|---|---|',
  ];
  for (const r of rows) {
    const status = r.status === 'accepted' ? `accepted: ${r.reason}` : r.status;
    out.push(
      `| ${r.state} | ${r.node} | ${r.prop} | ${r.web} | ${r.gpui} | ${r.delta ?? ''} | ${status} |`,
    );
  }
  return out.join('\n');
};

export const side = async (name: string) => {
  await run([
    'montage',
    `${DIR}/web-${name}.png`,
    `${DIR}/gpui-${name}.png`,
    '-tile',
    '2x1',
    '-geometry',
    '+8+0',
    '-background',
    '#808080',
    `${DIR}/side-${name}.png`,
  ]);
  const out = await run([
    'compare',
    '-metric',
    'AE',
    '-fuzz',
    '10%',
    `${DIR}/web-${name}.png`,
    `${DIR}/gpui-${name}.png`,
    'null:',
  ]);
  return `${name}: ${out.trim()} differing pixels at fuzz 10% (info only)`;
};
