// Two windows of the real app over its one backend: a terminal's output, the tabs and a scheduled
// run's question each belong to one window. Needs Xvfb, openbox and Go.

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

const addEveryMinute = async (name: string): Promise<void> => {
  await app.mode('automations');
  await app.clickOn('automations-add', 0);
  await app.clickOn('menu-item-new-script', 0);
  const fill = async (testid: string, value: string) => {
    await app.clickOn(testid, 0);
    await app.key('secondary-a', 0);
    await app.type(value, 0);
  };
  await fill('script-dialog-name', name);
  await fill('script-dialog-command', 'echo prompt-routing');
  await app.clickOn('run-file-tab-schedule', 0);
  await app.clickOn('script-schedule', 0);
  await fill('schedule-cron', '* * * * *');
  await app.match('schedule-next', { text: 'Next:' }, 0);
  await app.clickOn('run-file-save', 0);
  await until(
    'the file is saved',
    async () => (await shown('run-file-discard', 0))[0]?.disabled,
    (disabled) => disabled === true,
  );
  await app.clickOn('run-file-close', 0);
  await app.gone('run-file-dialog', 0);
};

test('a due run asks in the main window only, and "Not now" skips it in both', async () => {
  app = await stage().launch();
  const other = await secondWindow();
  await addEveryMinute('Routed echo');
  await app.mode('automations', other);

  await until(
    'the question',
    () => shown('schedule-confirm', 0),
    (found) => found.length > 0,
    90_000,
  );
  expect(await shown('schedule-confirm', other)).toHaveLength(0);

  await app.clickOn('schedule-confirm-decline', 0);
  await app.gone('schedule-confirm', 0);
  expect(await shown('schedule-confirm', other)).toHaveLength(0);
  for (const n of [0, other]) {
    await app.clickOn('toggle-operations-panel', n);
    await until(
      `the declined run in window ${n}`,
      () => shown('op-row', n),
      (ops) => ops.some((op) => op.attrs?.['data-op-id']?.startsWith('run:')),
    );
  }
}, 180_000);
