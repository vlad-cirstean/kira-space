// Re-exports the DB suite's Testcontainers harness so tests/e2e-real/*.spec.ts can start the same
// real Postgres container without duplicating it, mirroring tests/e2e/support/pg.ts's own
// precedent.
export {
  DOCKER_UNAVAILABLE_MESSAGE,
  isDockerAvailable,
} from '../../../../../packages/db-fixtures/support/docker';
export {
  type PgFixture,
  startPostgres,
} from '../../../../../packages/db-fixtures/support/postgres';
