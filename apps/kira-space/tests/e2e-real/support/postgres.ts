// Re-exports the DB suite's Testcontainers harness so e2e-real specs start the same real Postgres, as tests/e2e/support/pg.ts does.
export {
  DOCKER_UNAVAILABLE_MESSAGE,
  isDockerAvailable,
} from '../../../../../packages/db-fixtures/support/docker';
export {
  type PgFixture,
  startPostgres,
} from '../../../../../packages/db-fixtures/support/postgres';
