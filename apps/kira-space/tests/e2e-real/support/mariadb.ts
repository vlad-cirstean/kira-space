// Re-exports the DB suite's Testcontainers harness so e2e-real specs start the same real MariaDB container (as support/postgres.ts does).
export {
  DOCKER_UNAVAILABLE_MESSAGE,
  isDockerAvailable,
} from '../../../../../packages/db-fixtures/support/docker';
export {
  type MariaFixture,
  startMariadb,
} from '../../../../../packages/db-fixtures/support/mariadb';
