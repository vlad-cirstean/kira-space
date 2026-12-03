import { describe, expect, test } from 'bun:test';
import type { DdlSchema } from '../../../frontend/src/studio/views/console/ddl';
import { ddlDiagnostics } from '../../../frontend/src/studio/views/console/sqlDiagnostics';
import { sqlHoverSource } from '../../../frontend/src/studio/views/console/sqlHover';

const SCHEMA: DdlSchema = {
  tables: [
    {
      name: 'orders',
      columns: [
        { name: 'id', type: 'integer' },
        { name: 'total', type: 'numeric' },
      ],
    },
  ],
};

describe('a CTE shadowing a DDL table name (P12 round 2 F7)', () => {
  test('ddlDiagnostics reports no false-positive unknown column for a CTE-only column', () => {
    const sql = 'WITH orders AS (SELECT 1 AS n) SELECT orders.n FROM orders';
    const issues = ddlDiagnostics('postgres', sql, SCHEMA);
    expect(issues).toEqual([]);
  });

  const sql = 'WITH orders AS (SELECT 1 AS id) SELECT orders.id FROM orders';

  test('sqlHover resolves the qualifier to nothing (the CTE), not the base table', () => {
    const source = sqlHoverSource('postgres', SCHEMA);
    expect(source).toBeDefined();
    // +1: lands one character inside "id" rather than right at the boundary "." node.
    const pos = sql.indexOf('orders.id') + 'orders.'.length + 1;
    const info = source?.(sql, pos);
    expect(info).toBeNull();
  });
});
