import { readFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { MariaDbContainer, type StartedMariaDbContainer } from '@testcontainers/mariadb';
import { createConnection } from 'mysql2/promise';
import { Wait } from 'testcontainers';
import { baseConnectionConfig } from './common';
import type { ResolvedConnectionConfig } from './connectionConfig';
import { resolveDockerHost } from './docker';

resolveDockerHost();

const IMAGE = 'mariadb:11.4.13';
const ROOT_PASSWORD = 'kira';
const DATABASE = 'kira_test';
const ANALYTICS_DATABASE = 'kira_analytics';
const USERNAME = 'kira';
const PASSWORD = 'kira';
const STARTUP_TIMEOUT_MS = 120_000;
const BIG_ROWS = 1_000_000;
const SEED_SQL_PATH = resolve(__dirname, '../fixtures/0002_mariadb_seed.sql');

export interface MariaFixture {
  container: StartedMariaDbContainer;
  config: ResolvedConnectionConfig; // ready to hand to the adapter
  uri: string;
  stop(): Promise<void>;
}

// One container per test process, same discipline as support/postgres.ts.
let memoized: Promise<MariaFixture> | null = null;

export function startMariadb(opts?: { seedBigTable?: boolean }): Promise<MariaFixture> {
  if (!memoized) memoized = start(opts);
  return memoized;
}

async function start(opts?: { seedBigTable?: boolean }): Promise<MariaFixture> {
  const container = await new MariaDbContainer(IMAGE)
    .withDatabase(DATABASE)
    .withUsername(USERNAME)
    .withUserPassword(PASSWORD)
    .withRootPassword(ROOT_PASSWORD)
    .withCommand(['--performance-schema=ON'])
    // The image ships healthcheck.sh; this is more reliable than a log match.
    .withHealthCheck({
      test: ['CMD', 'healthcheck.sh', '--connect', '--innodb_initialized'],
      interval: 2000,
      timeout: 5000,
      retries: 60,
    })
    .withWaitStrategy(Wait.forHealthCheck())
    .withStartupTimeout(STARTUP_TIMEOUT_MS)
    .start();

  const host = container.getHost();
  const port = container.getPort();
  const uri = `mariadb://${USERNAME}:${PASSWORD}@${host}:${port}/${DATABASE}`;

  // Root connection loads the seed (the server splits statements) and builds the extra fixtures.
  const rootConn = await createConnection({
    host,
    port,
    user: 'root',
    password: ROOT_PASSWORD,
    database: DATABASE,
    multipleStatements: true,
  });
  try {
    await rootConn.query(await readFile(SEED_SQL_PATH, 'utf8'));
    // A second database, mirroring the Postgres fixture's `analytics` schema — MariaDB has no
    // schema level, so a second *database* is the equivalent.
    await rootConn.query(`CREATE DATABASE IF NOT EXISTS \`${ANALYTICS_DATABASE}\``);
    await rootConn.query(
      `CREATE TABLE IF NOT EXISTS \`${ANALYTICS_DATABASE}\`.events (
         id INT AUTO_INCREMENT PRIMARY KEY,
         event_name VARCHAR(255) NOT NULL,
         occurred_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
       )`,
    );
    await rootConn.query(
      `INSERT INTO \`${ANALYTICS_DATABASE}\`.events (event_name) VALUES ('signup'), ('login')`,
    );
    await rootConn.query(`GRANT SELECT ON \`${ANALYTICS_DATABASE}\`.* TO '${USERNAME}'@'%'`);
    await rootConn.query('FLUSH PRIVILEGES');

    // Gated: the harness only proves the table builds; the paging tests are what consume 1M rows.
    // Default true because they do.
    if (opts?.seedBigTable ?? true) {
      await rootConn.query(
        `INSERT INTO \`${DATABASE}\`.big_rows (id, payload)
         SELECT seq, MD5(seq) FROM seq_1_to_${BIG_ROWS}`,
      );
      await rootConn.query(`ANALYZE TABLE \`${DATABASE}\`.big_rows`);
    }
  } finally {
    await rootConn.end();
  }

  const config: ResolvedConnectionConfig = baseConnectionConfig({
    id: 'test-mariadb',
    name: 'Test MariaDB',
    kind: 'mariadb',
    host,
    port,
    database: DATABASE,
    username: USERNAME,
    password: PASSWORD,
  });

  return {
    container,
    config,
    uri,
    async stop() {
      memoized = null;
      await container.stop();
    },
  };
}
