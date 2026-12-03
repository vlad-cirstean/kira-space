// Re-exports the DB suite's temp-file fixture, mirroring tests/e2e/support/sqlite.ts's own
// precedent — so it starts the same real SQLite database without duplicating it.
export {
  SQLITE_UNAVAILABLE_MESSAGE,
  type SqliteFixture,
  sqliteAvailable,
  startSqlite,
} from '../../../../../packages/db-fixtures/support/sqlite';
