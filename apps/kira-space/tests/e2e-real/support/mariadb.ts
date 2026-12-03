// Re-exports the DB suite's Testcontainers harness for a real MariaDB container, like
// support/postgres.ts.
export {
  DOCKER_UNAVAILABLE_MESSAGE,
  isDockerAvailable,
} from '../../../../../packages/db-fixtures/support/docker';
export {
  type MariaFixture,
  startMariadb,
} from '../../../../../packages/db-fixtures/support/mariadb';
