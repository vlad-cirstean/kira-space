import type { StartedTestContainer } from 'testcontainers';

// Kafka has no .sql-file seeding path either (mirrors 0004_redis_seed.ts's own JS/TS seed
// function) — run once against a fresh broker by support/kafka.ts.
export const ORDERS_TOPIC = 'orders';
export const EMPTY_TOPIC = 'empty-topic'; // exercises a topic with zero messages
export const ORDERS_PARTITION_COUNT = 2;
export const ORDERS_MESSAGE_COUNT = 6; // > one partition's worth, so browsing genuinely spans both
export const CONSUMER_GROUP = 'kira-test-group';

// The seed runs the broker's own CLI inside the container instead of a JS Kafka client. That keeps
// a JS client out of the Playwright/Node process, so `tests/e2e` needs only the Electron-ABI build
// of the driver under test, and it stops the seed from registering CONSUMER_GROUP by joining it.
const BOOTSTRAP = 'localhost:9092';
const SEED_FILE = '/tmp/kira-orders-seed.txt';

// Belt-and-suspenders: even via the correct in-container listener, the broker's self-managed KRaft
// metadata quorum can still be a beat behind the port opening, so the very first admin call after
// `.start()` resolves can lose a narrow race.
const ADMIN_READY_RETRIES = 4;
const ADMIN_READY_RETRY_DELAY_MS = 1_000;

async function exec(
  container: StartedTestContainer,
  command: string[],
  retries = 0,
): Promise<void> {
  for (let attempt = 0; ; attempt++) {
    const { exitCode, output } = await container.exec(command);
    if (exitCode === 0) return;
    if (attempt >= retries) {
      throw new Error(`kafka seed command failed (${command.join(' ')}): ${output}`);
    }
    await new Promise((resolve) => setTimeout(resolve, ADMIN_READY_RETRY_DELAY_MS));
  }
}

export async function seedKafka(container: StartedTestContainer): Promise<void> {
  // Only the first admin call actually needs the retry budget — once this one succeeds the quorum
  // is provably ready, so every later call in this function keeps its normal single-attempt exec.
  await exec(
    container,
    [
      'kafka-topics',
      '--bootstrap-server',
      BOOTSTRAP,
      '--create',
      '--topic',
      ORDERS_TOPIC,
      '--partitions',
      String(ORDERS_PARTITION_COUNT),
      '--replication-factor',
      '1',
    ],
    ADMIN_READY_RETRIES,
  );
  await exec(container, [
    'kafka-topics',
    '--bootstrap-server',
    BOOTSTRAP,
    '--create',
    '--topic',
    EMPTY_TOPIC,
    '--partitions',
    '1',
    '--replication-factor',
    '1',
  ]);

  const lines = Array.from(
    { length: ORDERS_MESSAGE_COUNT },
    (_, i) => `source:seed\tkey-${i}\t${JSON.stringify({ seq: i })}`,
  ).join('\n');
  await container.copyContentToContainer([
    { content: `${lines}\n`, target: SEED_FILE, mode: 0o644 },
  ]);
  await exec(container, [
    'sh',
    '-c',
    `kafka-console-producer --bootstrap-server ${BOOTSTRAP} --topic ${ORDERS_TOPIC} ` +
      '--property parse.key=true --property parse.headers=true ' +
      `< ${SEED_FILE}`,
  ]);

  await exec(container, [
    'kafka-consumer-groups',
    '--bootstrap-server',
    BOOTSTRAP,
    '--group',
    CONSUMER_GROUP,
    '--topic',
    ORDERS_TOPIC,
    '--reset-offsets',
    '--to-earliest',
    '--execute',
  ]);
}
