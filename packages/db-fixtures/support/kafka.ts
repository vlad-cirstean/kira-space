import { KafkaContainer, type StartedKafkaContainer } from '@testcontainers/kafka';
import { seedKafka } from '../fixtures/0005_kafka_seed';
import type { ResolvedConnectionConfig } from './connectionConfig';
import { resolveDockerHost } from './docker';

resolveDockerHost();

// confluentinc/cp-kafka, not apache/kafka — the latter's listener never opens under Testcontainers'
// bootstrap.
const IMAGE = 'confluentinc/cp-kafka:8.0.7';
// KafkaContainer's own internal PLAINTEXT listener port — not exported by @testcontainers/kafka,
// so pinned here (kafka-container.js's own `KAFKA_PORT` constant).
const KAFKA_PORT = 9093;
const STARTUP_TIMEOUT_MS = 120_000;

export interface KafkaFixture {
  container: StartedKafkaContainer;
  config: ResolvedConnectionConfig; // ready to hand to the adapter
  host: string;
  port: number;
  stop(): Promise<void>;
}

// One container per test process, same discipline as support/redis.ts.
let memoized: Promise<KafkaFixture> | null = null;

export function startKafka(): Promise<KafkaFixture> {
  if (!memoized) memoized = start();
  return memoized;
}

async function start(): Promise<KafkaFixture> {
  const container = await new KafkaContainer(IMAGE)
    .withKraft()
    // With only one broker to replicate to, __transaction_state can never be created, so any
    // transactional producer (test 21's commit-marker seed) wedges the broker's InitProducerId
    // handling indefinitely.
    .withEnvironment({ KAFKA_TRANSACTION_STATE_LOG_REPLICATION_FACTOR: '1' })
    .withStartupTimeout(STARTUP_TIMEOUT_MS)
    .start();

  const host = container.getHost();
  const port = container.getMappedPort(KAFKA_PORT);

  await seedKafka(container);

  const now = new Date().toISOString();
  const config: ResolvedConnectionConfig = {
    id: 'test-kafka',
    sortOrder: 0,
    createdAt: now,
    updatedAt: now,
    name: 'Test Kafka',
    kind: 'kafka',
    color: 'orange',
    mode: 'fields',
    readOnly: false,
    host,
    port,
    database: null,
    username: null,
    uri: null,
    options: {},
    autoExplain: false,
    throttlePerSec: 0,
    explainThresholdRows: 0,
    mcpEnabled: false,
    mcpDescription: '',
    mcpReadMode: 'allow',
    mcpWriteMode: 'prompt',
    mcpDdlMode: 'deny',
    mcpAutoExplain: true,
    mcpReview: { read: 'inherit', write: 'inherit', ddl: 'inherit', masked: 'inherit' },
    mcpMaskedMode: 'inherit',
    mcpStatementTimeoutSec: 10,
    mcpTables: null,
    maskReviewOn: false,
    password: null,
  };

  return {
    container,
    config,
    host,
    port,
    async stop() {
      memoized = null;
      await container.stop();
    },
  };
}
