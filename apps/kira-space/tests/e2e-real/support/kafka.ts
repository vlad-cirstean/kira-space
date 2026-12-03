// Re-exports the DB suite's Testcontainers harness so e2e-real specs start the same real Kafka container (as support/postgres.ts does).
export {
  type KafkaFixture,
  startKafka,
} from '../../../../../packages/db-fixtures/support/kafka';
