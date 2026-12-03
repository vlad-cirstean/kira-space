// Sole contact with `sql-formatter`, dynamically imported in format.ts to stay out of the boot bundle.
// A static re-export here lets Rollup tree-shake to the five used dialects; an inline `await import('sql-formatter')` cost twice the bundle (75 KB vs 38 KB).
export { clickhouse, formatDialect, mariadb, mysql, postgresql, sqlite } from 'sql-formatter';
