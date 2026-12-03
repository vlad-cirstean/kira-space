// Re-exports the DB suite's temp-file fixture so e2e-real specs start the same real SQLite database (as tests/e2e/support/sqlite.ts does).
export {
  SQLITE_UNAVAILABLE_MESSAGE,
  type SqliteFixture,
  sqliteAvailable,
  startSqlite,
} from '../../../../../packages/db-fixtures/support/sqlite';
