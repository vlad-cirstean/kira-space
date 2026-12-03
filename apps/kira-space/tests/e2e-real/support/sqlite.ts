// Re-exports the DB suite's temp-file fixture for a real SQLite database, like
// tests/e2e/support/sqlite.ts.
export {
  SQLITE_UNAVAILABLE_MESSAGE,
  type SqliteFixture,
  sqliteAvailable,
  startSqlite,
} from '../../../../../packages/db-fixtures/support/sqlite';
