// Sole `sql-formatter` contact, dynamically imported by format.ts to stay out of the boot bundle.
// Static re-export tree-shakes to five dialects (38 KB, not 75).
export { clickhouse, formatDialect, mariadb, mysql, postgresql, sqlite } from 'sql-formatter';
