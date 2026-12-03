// Sole contact with `sql-formatter`, reached via dynamic `import()` in format.ts so it stays out of the boot bundle.
// A static re-export here lets Rollup tree-shake to the five used dialects; an inline `await import('sql-formatter')`
// measured twice the bundle cost (75 KB vs 38 KB).
export { clickhouse, formatDialect, mariadb, mysql, postgresql, sqlite } from 'sql-formatter';
