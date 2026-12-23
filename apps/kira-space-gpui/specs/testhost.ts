// The `grid` view on `kira-testhost`, seen through the node list the window hook gives, so a spec
// can compare the two hosts. Protocol: `docs/architecture/gpui-testing.md`.

import { spawn } from 'node:child_process';
import { createInterface } from 'node:readline';
import { binary, buildCrate } from './cargo';
import type { Button, Modifier, NodeInfo } from './driver';

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface TreeNode {
  testid?: string;
  attrs?: Record<string, string>;
  selected?: boolean;
  box: Rect;
  text?: string;
  children?: TreeNode[];
}

interface Reply {
  result?: unknown;
  error?: { kind: string; message: string };
  errors?: { message: string }[];
  tree?: TreeNode;
}

/** The hook's id of a node of the data grid. */
const idOf = (node: TreeNode, row: string): string => {
  const column = node.attrs?.['data-column'];
  if (node.testid === 'grid-header-cell') return `grid-header:${column}`;
  if (node.testid === 'grid-gutter-cell') return `grid-gutter:${row}`;
  if (node.testid === 'grid-cell') return `grid-cell:${row}:${column}`;
  return node.testid ?? '';
};

const WRAPPERS = new Set(['', 'data-grid', 'grid-viewport', 'grid-row']);

const listOf = (node: TreeNode, row: string, into: NodeInfo[]): NodeInfo[] => {
  const id = idOf(node, row);
  if (node.text === undefined && !WRAPPERS.has(id)) {
    into.push({
      id,
      ...node.box,
      text: node.children?.find((child) => child.text !== undefined)?.text ?? '',
      color: '',
      background: null,
      fontSize: 0,
      selected: node.selected ?? false,
      attrs: node.attrs ?? {},
    });
    return into;
  }
  for (const child of node.children ?? []) listOf(child, node.attrs?.['data-row'] ?? row, into);
  return into;
};

export const launchTestHost = async (
  view: string,
  args: string[],
  width: number,
  height: number,
) => {
  buildCrate('kira-testhost', process.env);
  const proc = spawn(binary('kira-testhost'), [], { stdio: ['pipe', 'pipe', 'inherit'] });
  const waiting: Array<(line: string) => void> = [];
  createInterface({ input: proc.stdout }).on('line', (line) => waiting.shift()?.(line));
  let tree: TreeNode = { box: { x: 0, y: 0, w: 0, h: 0 } };
  let id = 0;

  const send = async (cmd: string, fields: Record<string, unknown> = {}): Promise<unknown> => {
    const line = new Promise<string>((done, fail) => {
      proc.once('exit', () => fail(new Error(`kira-testhost exited during ${cmd}`)));
      waiting.push(done);
    });
    id += 1;
    proc.stdin.write(`${JSON.stringify({ id, cmd, ...fields })}\n`);
    const reply = JSON.parse(await line) as Reply;
    proc.removeAllListeners('exit');
    const failure = reply.error ?? reply.errors?.[0];
    if (failure) throw new Error(`${cmd}: ${failure.message}`);
    if (reply.tree) tree = reply.tree;
    return reply.result;
  };

  await send('open', { view, args, width, height, storage: {}, now: 0, windowKey: 'main' });

  return {
    mouse: async (
      type: 'move' | 'down' | 'up',
      x: number,
      y: number,
      modifiers: Modifier[] = [],
      clicks = 1,
      button: Button = 'left',
    ): Promise<void> => {
      await send('mouse', { type, x, y, modifiers, clicks, button });
    },
    wheel: async (x: number, y: number, dx: number, dy: number): Promise<void> => {
      await send('wheel', { x, y, dx, dy });
    },
    press: async (key: string): Promise<boolean> =>
      ((await send('key', { key })) as { handled: boolean }).handled,
    type: async (text: string): Promise<void> => {
      await send('text', { text });
    },
    clipboard: async (): Promise<string | null> =>
      ((await send('clipboard')) as { text: string | null }).text,
    setClipboard: async (text: string): Promise<void> => {
      await send('clipboard', { text });
    },
    // Every reply comes after a full draw.
    frame: async (): Promise<void> => {},
    nodes: async (prefix: string): Promise<NodeInfo[]> =>
      listOf(tree, '', []).filter((node) => node.id.startsWith(prefix)),
    close: async (): Promise<void> => {
      proc.stdin.end();
    },
  };
};

export type TestHostApp = Awaited<ReturnType<typeof launchTestHost>>;
