// The data grid of the real app under real X input: a click at any edge of a painted box lands on
// that cell, and selection, copy, scroll and edit work through the server's own pointer and keys.
// Needs Xvfb, openbox and Go.

import { Database } from 'bun:sqlite';
import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { type App, find, type Node, textOf, until, useStage } from './desktop';
import { cell, cellShows, connect, createConnection, openPath } from './studio';

let app: App;
const stage = useStage(() => app);

const COLUMNS = ['id', 'hash', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l'];
const ROWS = 200;
/** The rows of one page. */
const PAGE = 100;

/** The app with the table `items` open, its `id` and `hash` cells counting from 1. */
const openGrid = async (): Promise<void> => {
  app = await stage().launch();
  await app.mode('studio');
  const path = join(app.home, 'grid.db');
  const db = new Database(path);
  const rest = COLUMNS.slice(1).map((name) => `${name} TEXT NOT NULL`);
  db.run(`CREATE TABLE items (id INTEGER PRIMARY KEY, ${rest.join(', ')})`);
  const insert = db.prepare(`INSERT INTO items VALUES (${COLUMNS.map(() => '?').join(', ')})`);
  db.transaction(() => {
    for (let n = 1; n <= ROWS; n++) {
      insert.run(n, `h${n}`, ...COLUMNS.slice(2).map((name) => `${name}-${n}`));
    }
  })();
  db.close();
  await createConnection(app, { name: 'Grid', kind: 'sqlite', database: path });
  await connect(app, 'Grid');
  await openPath(app, 'Grid', ['database:main', 'database:main/table:items']);
  await cellShows(app, 0, 'hash', 'h1');
};

type Point = [number, number];
const centre = (node: Node): Point => {
  const box = node.clip ?? node.box;
  return [box.x + box.w / 2, box.y + box.h / 2];
};

const click = async ([x, y]: Point, modifiers: string[] = []): Promise<void> => {
  await app.mouse('down', x, y, 0, modifiers);
  await app.mouse('up', x, y, 0, modifiers);
};

/** The selected cells as `row:column`, in row then column order. */
const selection = async (): Promise<string[]> =>
  find(await app.look(0), 'grid-row').flatMap((row) =>
    find(row, 'grid-cell')
      .filter((c) => c.attrs?.['data-selected'] === 'true')
      .map((c) => `${row.attrs?.['data-row']}:${c.attrs?.['data-column']}`),
  );

const selects = (what: string, ok: (cells: string[]) => boolean) => until(what, selection, ok);
const only = (id: string) => selects(`only ${id}`, (cells) => cells.join() === id);

const clipboard = async (): Promise<string> =>
  ((await app.send('clipboard')) as { text: string | null }).text ?? '';

const copied = async (): Promise<string> => {
  await app.send('clipboard', { text: '' });
  await app.key('secondary-c', 0);
  return until('a copy', clipboard, (text) => text !== '');
};

const marked = async (testid: string, column: string): Promise<Node> => {
  const found = find(await app.look(0), testid).find((n) => n.attrs?.['data-column'] === column);
  if (!found) throw new Error(`no ${testid} of ${column}`);
  return found;
};

const gutter = async (row: number): Promise<Node> => {
  const found = find(await app.look(0), 'grid-gutter-cell').find(
    (n) => textOf(n).trim() === String(row + 1),
  );
  if (!found) throw new Error(`no gutter cell of row ${row}`);
  return found;
};

test('a click at any edge of a painted box hits that cell', async () => {
  await openGrid();
  for (const [row, column] of [
    [0, 'id'],
    [3, 'hash'],
    [7, 'id'],
  ] as const) {
    const { box } = await cell(app, row, column);
    const [cx, cy] = [box.x + box.w / 2, box.y + box.h / 2];
    const points: Point[] = [
      [cx, cy],
      [box.x + 1, cy],
      [box.x + box.w - 1, cy],
      [cx, box.y + 1],
      [cx, box.y + box.h - 1],
    ];
    for (const at of points) {
      // Another cell in between, so a click that misses leaves a different selection.
      await click(centre(await cell(app, 1, 'a')));
      await only('1:a');
      await click(at);
      await only(`${row}:${column}`);
    }
  }
}, 180_000);

test('selection and keyboard copy, per selection kind', async () => {
  await openGrid();

  await click(centre(await gutter(0)));
  await click(centre(await gutter(1)), ['shift']);
  await selects('two rows', (cells) => cells.includes('0:id') && cells.includes('1:hash'));
  expect((await copied()).split('\n')).toHaveLength(2);

  await click(centre(await marked('grid-header-cell', 'id')));
  await selects('the column', (cells) => cells.includes('0:id') && cells.includes('5:id'));
  expect((await copied()).split('\n')).toHaveLength(PAGE);

  await click(centre(await cell(app, 0, 'id')));
  await click(centre(await cell(app, 2, 'id')), ['shift']);
  expect(await copied()).toBe('1\n2\n3');

  await click(centre(await cell(app, 1, 'id')));
  expect(await copied()).toBe('2');

  // The drag starts on the cell just clicked: without a press elsewhere between, a fast run makes
  // a double click of it, which opens the editor.
  await click(centre(await cell(app, 0, 'a')));
  await only('0:a');
  const [fromX, fromY] = centre(await cell(app, 1, 'id'));
  const [toX, toY] = centre(await cell(app, 4, 'hash'));
  await app.mouse('down', fromX, fromY, 0);
  await app.mouse('move', (fromX + toX) / 2, (fromY + toY) / 2, 0);
  await app.mouse('move', toX, toY, 0);
  await app.mouse('up', toX, toY, 0);
  await selects('the dragged block', (cells) => cells.length === 8);
  expect(await copied()).toBe('2\th2\n3\th3\n4\th4\n5\th5');
}, 180_000);

test('the wheel scrolls both ways and a typed edit copies back', async () => {
  await openGrid();
  const [x, y] = centre(await cell(app, 4, 'id'));
  const wheel = (dx: number, dy: number) => app.send('wheel', { window: 0, x, y, dx, dy });
  const shownRows = async () =>
    find(await app.look(0), 'grid-row').map((r) => Number(r.attrs?.['data-row']));
  const shownColumns = async () =>
    find(await app.look(0), 'grid-header-cell').map((c) => c.attrs?.['data-column']);

  await wheel(0, 2000);
  await until('rows further down', shownRows, (rows) => !rows.includes(0));
  await wheel(0, -4000);
  await until('the first row', shownRows, (rows) => rows.includes(0));
  await wheel(4000, 0);
  await until('the last column', shownColumns, (names) => names.includes('l'));
  await wheel(-4000, 0);
  await until('the first column', shownColumns, (names) => names.includes('id'));

  await app.doubleClick(await cell(app, 0, 'hash'), 0);
  await app.waitFor('cell-editor', 0);
  await app.key('secondary-a', 0);
  await app.type('abc', 0);
  await app.key('enter', 0);
  await cellShows(app, 0, 'hash', 'abc');
  await click(centre(await cell(app, 0, 'hash')));
  await only('0:hash');
  expect(await copied()).toBe('abc');
}, 180_000);
