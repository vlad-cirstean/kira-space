// Re-exports the DB suite's Testcontainers harness for a real Kafka container, like
// support/postgres.ts.
export {
  type KafkaFixture,
  startKafka,
} from '../../../../../packages/db-fixtures/support/kafka';
