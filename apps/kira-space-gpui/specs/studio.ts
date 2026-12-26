// The database module of the real app: a connection made as its file, then tree, grid and pager.

import { type App, find, type Node, textOf, until } from './desktop';

export interface Connection {
  name: string;
  kind: string;
  host?: string;
  port?: number;
  database?: string;
  username?: string;
  password?: string;
}

/** A connection is a file the dialog writes with engine defaults, so a spec makes it by call. */
export const createConnection = (app: App, spec: Connection): Promise<unknown> =>
  app.call('ConnectionsService.Create', {
    color: 'none',
    mode: 'fields',
    readOnly: false,
    host: null,
    port: null,
    database: null,
    username: null,
    password: null,
    uri: null,
    options: {},
    preconnect: null,
    preconnectSidecar: false,
    preconnectDelaySec: 0,
    autoExplain: false,
    throttlePerSec: 0,
    mcpEnabled: false,
    mcpDescription: '',
    mcpReadMode: 'allow',
    mcpWriteMode: 'prompt',
    mcpDdlMode: 'deny',
    mcpAutoExplain: true,
    ...spec,
  });

const connectionRow = (app: App, name: string, n = 0): Promise<Node> =>
  app.match('tree-row', { attrs: { kind: 'connection' }, text: name }, n);

const connected = (app: App, name: string, n: number): Promise<Node> =>
  app.match('tree-row', { attrs: { kind: 'connection', status: 'connected' }, text: name }, n);

/** Connects from the row's menu; resolves once the server answered. */
export async function connect(app: App, name: string, n = 0): Promise<void> {
  await app.click(await connectionRow(app, name, n), n, 'right');
  await app.clickOn('menu-item-connect', n);
  await connected(app, name, n);
}

/** What the server reported as its version, read from the status dot's tooltip. */
export async function serverVersion(app: App, name: string, n = 0): Promise<string> {
  const [dot] = find(await connected(app, name, n), 'status-dot');
  if (!dot) throw new Error(`no status dot for ${name}`);
  await app.mouse('move', dot.box.x + dot.box.w / 2, dot.box.y + dot.box.h / 2, n);
  const tip = await app.waitFor('tooltip', n);
  return textOf(tip);
}

// The windows share what is expanded, so a row another window opened is left open.
const expand = async (app: App, row: Node, n: number) => {
  const [mark] = find(row, 'tree-twisty');
  if (!mark) throw new Error(`no twisty in ${textOf(row)}`);
  if (mark.label === 'Expand') await app.click(mark, n);
};

// Only the connection rows name their connection: paths below them are unique per spec.
const treeRow = (app: App, path: string, n: number) =>
  app.match('tree-row', { attrs: { path } }, n);

/** Expands `connection` down to the last of `paths` and opens it. */
export async function openPath(app: App, name: string, paths: string[], n = 0): Promise<void> {
  const connection = await connectionRow(app, name, n);
  await expand(app, connection, n);
  for (const path of paths.slice(0, -1)) {
    await expand(app, await treeRow(app, path, n), n);
  }
  await app.doubleClick(await treeRow(app, paths.at(-1) as string, n), n);
}

export const cell = async (app: App, row: number, column: string, n = 0): Promise<Node> => {
  const found = await until(
    `cell ${row} of ${column}`,
    async () =>
      find(await app.look(n), 'grid-row')
        .filter((r) => r.attrs?.['data-row'] === String(row))
        .flatMap((r) => find(r, 'grid-cell'))
        .filter((c) => c.attrs?.['data-column'] === column),
    (cells) => cells.length > 0,
  );
  return found[0] as Node;
};

export const cellShows = (app: App, row: number, column: string, text: string, n = 0) =>
  until(
    `"${text}" in row ${row} of ${column}`,
    async () => textOf(await cell(app, row, column, n)),
    (shown) => shown === text,
  );

/** The number in the gutter of the first row shown. */
export const firstRow = (app: App, wanted: string, n = 0) =>
  until(
    `page starting at row ${wanted}`,
    async () =>
      textOf(find(await app.look(n), 'grid-gutter-cell')[0] ?? { box: { x: 0, y: 0, w: 0, h: 0 } }),
    (shown) => shown.trim() === wanted,
  );

/** Types `value` into a cell, then commits the pending change. */
export async function edit(
  app: App,
  row: number,
  column: string,
  value: string,
  n = 0,
): Promise<void> {
  await app.doubleClick(await cell(app, row, column, n), n);
  await app.key('secondary-a', n);
  await app.type(value, n);
  await app.key('enter', n);
  await until(
    `${column} pending`,
    async () => (await cell(app, row, column, n)).attrs?.['data-pending'],
    (pending) => pending === 'true',
  );
  await app.clickOn('toolbar-commit-changes', n);
  await app.gone('toolbar-commit-changes', n);
  await cellShows(app, row, column, value, n);
}
