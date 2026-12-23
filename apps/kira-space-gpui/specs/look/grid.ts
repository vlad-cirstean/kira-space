// Grid look cases: web nodes from the Playwright capture against the GPUI grid through the hook.

import { type App, launch, type NodeInfo } from '../driver';
import { ROOT, SCRIPT } from './paths';
import { hex, run, type Value } from './table';

const SPIKE = `${ROOT}/examples/grid/testdata/spike-grid.json`;

export interface WebText {
  text: string;
  rect: { x: number; y: number; w: number; h: number };
  fontSize: number;
  color: string;
}
export interface WebNode {
  id: string;
  rect: { x: number; y: number; w: number; h: number };
  background: string;
  texts: WebText[];
}
export type WebState = { region: { w: number; h: number }; nodes: WebNode[] };

export interface GridCase {
  state: string;
  web: string;
  png: string;
  args: string[];
  window: string;
}

export const GRID_CASES: GridCase[] = [
  { state: 'grid', web: 'grid', png: 'grid', args: [], window: '746x440' },
  {
    state: 'grid-selection',
    web: 'gridSelection',
    png: 'grid-selection',
    args: ['--select', '0,0:2,1'],
    window: '746x440',
  },
  {
    state: 'grid-editor',
    web: 'gridEditor',
    png: 'grid-editor',
    args: ['--edit', '0,3'],
    window: '746x258',
  },
];

export const gridArgs = (extra: string[]) => ['--fixture', SPIKE, '--no-status', ...extra];
export const shotEnv = (window: string) => ({ KIRA_POC_WINDOW: window, KIRA_POC_NO_HOVER: '1' });

export const pick = (list: NodeInfo[], id: string) => list.find((n) => n.id === id);

const compareGrid = async (c: GridCase, web: WebState): Promise<Value[]> => {
  const app: App = await launch('grid', gridArgs(c.args), shotEnv(c.window));
  const values: Value[] = [];
  try {
    await app.frame();
    const list = await app.nodes('grid-');
    const editor = await app.find('cell-editor');
    if (editor) list.push(editor);
    const push = (node: string, prop: string, w: Value['web'], g: Value['gpui']) =>
      values.push({ state: c.state, node, prop, web: w, gpui: g });
    for (const wn of web.nodes) {
      const g = pick(list, wn.id);
      push(wn.id, 'present', 'yes', g ? 'yes' : 'no');
      if (!g) continue;
      push(wn.id, 'y', wn.rect.y, g.y);
      if (wn.id === 'cell-editor') {
        push(wn.id, 'x', wn.rect.x, g.x);
        push(wn.id, 'w', wn.rect.w, g.w);
        push(wn.id, 'h', wn.rect.h, g.h);
      } else if (wn.id.startsWith('grid-header:')) {
        push(wn.id, 'h', wn.rect.h, g.h);
      }
      push(wn.id, 'background', hex(wn.background), g.background);
      const parts = [pick(list, `${wn.id}/text`), pick(list, `${wn.id}/badge`)];
      wn.texts.forEach((wt, i) => {
        const gt = parts[i];
        const name = i === 0 ? wn.id : `${wn.id} PK`;
        push(name, 'text', wt.text, gt?.text ?? null);
        if (!gt) return;
        push(name, 'text x', wt.rect.x, gt.x);
        push(name, 'text right', wt.rect.x + wt.rect.w, gt.x + gt.w);
        push(name, 'text centre y', wt.rect.y + wt.rect.h / 2, gt.y + gt.h / 2);
        push(name, 'font size', wt.fontSize, gt.fontSize);
        push(name, 'colour', hex(wt.color), gt.color);
      });
    }
  } finally {
    await app.close();
  }
  return values;
};

/** Renders the case on GPUI into `shots/compare/gpui-<png>.png`, then measures it against web. */
export const runGridCase = async (c: GridCase, web: WebState): Promise<Value[]> => {
  await run(['sh', SCRIPT, 'grid', `compare/gpui-${c.png}`, '--', ...gridArgs(c.args)], {
    ...shotEnv(c.window),
  });
  return compareGrid(c, web);
};
