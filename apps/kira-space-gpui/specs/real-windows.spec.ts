// Two windows of the real app over its one backend: a terminal's output and the tabs each belong to
// one window. Needs Xvfb, openbox and Go.

import { Database } from 'bun:sqlite';
import { expect, test } from 'bun:test';
import { join } from 'node:path';
import { type App, find, textOf, until, useStage } from './desktop';
import { connect, createConnection, openPath } from './studio';

let app: App;
const stage = useStage(() => app);

/** Opens a window from the first one's title bar and answers its number. */
const secondWindow = async (): Promise<number> => {
  await app.clickOn('new-window', 0);
  await until(
    'two windows',
    async () => {
      await app.look(0);
      return app.windows.length;
    },
    (count) => count === 2,
  );
  const n = app.windows.find((open) => open.n !== 0)?.n as number;
  await app.waitFor('workbench-shell', n);
  return n;
};
const shown = async (testid: string, n: number) => find(await app.look(n), testid);
const tabs = async (n: number) => (await shown('tab', n)).map(textOf);

test('terminal output reaches only the window that owns the terminal', async () => {
  app = await stage().launch({ shell: 'echo READY\nexec cat' });
  const other = await secondWindow();
  await app.openTerminal('READY');
  await app.line('only-mine', 0);
  await app.shows('only-mine', 0);

  await app.mode('automations', other);
  await app.waitFor('tab-strip', other);
  expect(await shown('terminal-row', other)).toHaveLength(0);
  expect(JSON.stringify(await app.look(other))).not.toContain('only-mine');
  expect(await tabs(other)).toHaveLength(0);
}, 120_000);

test('each window keeps its own tabs, also after the app is started again', async () => {
  app = await stage().launch();
  const path = join(app.home, 'shop.db');
  const db = new Database(path);
  db.run('CREATE TABLE customers (id INTEGER PRIMARY KEY)');
  db.run('CREATE TABLE products (id INTEGER PRIMARY KEY)');
  db.close();

  const other = await secondWindow();
  await app.mode('studio', 0);
  await app.mode('studio', other);
  await createConnection(app, { name: 'Shared', kind: 'sqlite', database: path });
  await connect(app, 'Shared', 0);
  await openPath(app, 'Shared', ['database:main', 'database:main/table:customers'], 0);
  await openPath(app, 'Shared', ['database:main', 'database:main/table:products'], other);

  const own = async (first: number, second: number) => {
    for (const [n, table] of [
      [first, 'customers'],
      [second, 'products'],
    ] as const) {
      await until(
        `only ${table} in window ${n}`,
        () => tabs(n),
        (titles) => titles.length === 1 && titles[0] === table,
      );
    }
  };
  await own(0, other);

  const home = app.home;
  await app.quit();
  app = await stage().launch({ home });
  // Numbers follow the order the windows come back in: the one with customers is not always first.
  const numbers = await until(
    'both windows again',
    async () => {
      await app.look();
      return app.windows.map((open) => open.n);
    },
    (found) => found.length === 2,
  );
  const [a, b] = numbers as [number, number];
  await app.waitFor('tab', a);
  await app.waitFor('tab', b);
  const first = (await tabs(a))[0] === 'customers' ? a : b;
  await own(first, first === a ? b : a);
}, 180_000);
