// Re-exports the DB suite's Testcontainers harness for a real Postgres.
export {
  DOCKER_UNAVAILABLE_MESSAGE,
  isDockerAvailable,
} from '../../../../../packages/db-fixtures/support/docker';
export {
  type PgFixture,
  startPostgres,
} from '../../../../../packages/db-fixtures/support/postgres';
