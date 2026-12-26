// The real app on real databases: a SQLite file, and Postgres, MariaDB and Kafka in containers
// (`testsupport`'s own, from Go). The container cases are skipped without a Docker engine, and fail
// under KIRA_FLOW_DOCKER=require. Needs Xvfb, openbox and Go.

import { Database } from 'bun:sqlite';
import { afterAll, describe, expect, test } from 'bun:test';
import { execFileSync } from 'node:child_process';
import { join } from 'node:path';
import { SQL } from 'bun';
import { type App, find, type Program, textOf, until, useStage } from './desktop';
import {
  type Connection,
  cell,
  cellShows,
  connect,
  createConnection,
  edit,
  firstRow,
  openPath,
  serverVersion,
} from './studio';

let app: App;
const stage = useStage(() => app);

const engine = (): boolean => {
  try {
    execFileSync('docker', ['info'], { stdio: 'ignore', timeout: 10_000 });
    return true;
  } catch {
    if (process.env.KIRA_FLOW_DOCKER === 'require') throw new Error('docker: no engine');
    return false;
  }
};
const docker = engine();

interface Config {
  host: string;
  port: number;
  database: string;
  username: string;
  password: string;
}
const containers = new Map<string, Promise<Program>>();
/** One container of each kind per run, seeded. */
const container = async (kind: string): Promise<Config> => {
  let started = containers.get(kind);
  if (!started) {
    started = stage().program('./apps/kira-space/internal/adapters/testsupport/cmd/testfixture', [
      kind,
    ]);
    containers.set(kind, started);
  }
  return (await started).lines[0] as unknown as Config;
};
const connectionTo = (kind: string, name: string, config: Config): Connection => ({
  name,
  kind,
  host: config.host,
  port: config.port,
  database: config.database || undefined,
  username: config.username || undefined,
  password: config.password || undefined,
});

afterAll(async () => {
  for (const started of containers.values()) await (await started).stop();
}, 120_000);

const launch = async (): Promise<void> => {
  app = await stage().launch();
  await app.mode('studio');
};

test('a SQLite file: connect, read and write', async () => {
  await launch();
  const path = join(app.home, 'shop.db');
  const db = new Database(path);
  db.run('CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT NOT NULL)');
  db.run("INSERT INTO items VALUES (1, 'apple'), (2, 'pear'), (3, 'plum')");
  db.close();

  await createConnection(app, { name: 'Real SQLite', kind: 'sqlite', database: path });
  await connect(app, 'Real SQLite');
  expect(await serverVersion(app, 'Real SQLite')).toContain('SQLite 3.');
  await openPath(app, 'Real SQLite', ['database:main', 'database:main/table:items']);
  await cellShows(app, 2, 'name', 'plum');

  await edit(app, 1, 'name', 'quince');
  const written = new Database(path, { readonly: true });
  expect(written.query('SELECT name FROM items ORDER BY id').values()).toEqual([
    ['apple'],
    ['quince'],
    ['plum'],
  ]);
  written.close();
}, 180_000);

const SERVERS = [
  {
    kind: 'postgres',
    banner: /PostgreSQL \d+\./,
    // Postgres names a schema between the database and its tables.
    tables: ['database:kira_test', 'database:kira_test/schema:app'],
    bigRows: 'app.big_rows',
    items: 'app.order_items',
    url: (c: Config) => `postgres://${c.username}:${c.password}@${c.host}:${c.port}/${c.database}`,
  },
  {
    kind: 'mariadb',
    banner: /MariaDB \d+\./,
    tables: ['database:kira_test'],
    bigRows: 'big_rows',
    items: 'order_items',
    url: (c: Config) => `mariadb://${c.username}:${c.password}@${c.host}:${c.port}/${c.database}`,
  },
] as const;

describe.skipIf(!docker)('in a container', () => {
  for (const server of SERVERS) {
    const name = `Real ${server.kind}`;
    const open = (table: string) =>
      openPath(app, name, [...server.tables, `${server.tables.at(-1)}/table:${table}`]);
    const start = async (): Promise<Config> => {
      const config = await container(server.kind);
      await launch();
      await createConnection(app, connectionTo(server.kind, name, config));
      await connect(app, name);
      return config;
    };

    test(`${server.kind}: connect and edit round trip`, async () => {
      const config = await start();
      expect(await serverVersion(app, name)).toMatch(server.banner);
      await open('order_items');
      await cellShows(app, 0, 'id', '1');

      const column = 'quantity';
      const before = textOf(await cell(app, 0, column));
      const value = String(Number(before) + 1);
      await edit(app, 0, column, value);
      const sql = new SQL(server.url(config));
      const [row] = await sql.unsafe(`SELECT ${column} FROM ${server.items} WHERE id = 1`);
      expect(String(row[column])).toBe(value);
      await sql.close();
    }, 400_000);

    test(`${server.kind}: keyset paging forward and back`, async () => {
      await start();
      await open('big_rows');
      await firstRow(app, '1');
      const pager = async () => find(await app.look(0), 'pager')[0]?.attrs?.['data-pagination'];
      await until('keyset pagination', pager, (kind) => kind === 'keyset');

      await app.clickOn('pager-next', 0);
      await firstRow(app, '101');
      await cellShows(app, 0, 'id', '101');
      await app.clickOn('pager-prev', 0);
      await firstRow(app, '1');
      await cellShows(app, 0, 'id', '1');
    }, 400_000);
  }

  test('two kinds in one session both serve reads, and again after the app is started anew', async () => {
    const maria = await container('mariadb');
    const kafka = await container('kafka');
    await launch();
    await createConnection(app, connectionTo('mariadb', 'Survive MariaDB', maria));
    await createConnection(app, connectionTo('kafka', 'Survive Kafka', kafka));

    const reads = async () => {
      await connect(app, 'Survive MariaDB');
      await connect(app, 'Survive Kafka');
      await openPath(app, 'Survive MariaDB', [
        'database:kira_test',
        'database:kira_test/table:regions',
      ]);
      await app.waitFor('grid-row', 0);
      await openPath(app, 'Survive Kafka', ['topic:orders']);
      await app.match('stream-view', { attrs: { path: 'topic:orders' } }, 0);
      await app.waitFor('stream-row', 0);
    };
    await reads();

    const home = app.home;
    await app.quit();
    app = await stage().launch({ home });
    await app.mode('studio');
    await reads();
  }, 600_000);
});
