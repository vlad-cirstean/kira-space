// No redundant full parse on the hover path: a parse measured up to ~51ms on a 191KB document, over the app's 50ms
// interaction budget, with no debounce (unlike the lint path). `sql-tokens.ts`'s memo (module-level, keyed by (options,
// source) both compared by reference, size 2) means several calls over the same untouched document string in one
// interaction burst share one real tokenize.
//
// Proved by reference identity, not a call counter: an ES module's named export cannot be reassigned from outside to count
// calls. A memo hit is observable as "the exact same tree object comes back", which a fresh scan never produces (it builds
// new node objects).
import { describe, expect, test } from 'bun:test';
import { tokenizeSql } from '@shared/domain/sqlTokens';
import type { DdlSchema } from '../../../frontend/src/studio/views/console/ddl';
import { ddlDiagnostics } from '../../../frontend/src/studio/views/console/sqlDiagnostics';
import { sqlHoverSource } from '../../../frontend/src/studio/views/console/sqlHover';
import { tokenOptionsFor } from '../../../frontend/src/studio/views/console/sqlNodes';

describe('tokenizeSql — D2 memo: same (options, source) reference pair returns the cached tree', () => {
  test('two calls with the same dialect options and the same source string return the identical tree', () => {
    const sql = 'SELECT users.id FROM users';
    const options = tokenOptionsFor('postgres'); // memoised per dialect — same reference each call
    expect(tokenOptionsFor('postgres')).toBe(options); // sanity: the reference memo this relies on

    const first = tokenizeSql(sql, options);
    const second = tokenizeSql(sql, options);
    expect(second).toBe(first); // the memo hit — a fresh scan would build a new root object

    const third = tokenizeSql('SELECT 1', options);
    expect(third).not.toBe(first); // a genuinely different document is never served the wrong tree
  });

  test('a third distinct document evicts the oldest cache entry (size 2, FIFO)', () => {
    const options = tokenOptionsFor('mysql');
    const a = tokenizeSql('SELECT 1', options);
    tokenizeSql('SELECT 2', options);
    tokenizeSql('SELECT 3', options); // evicts 'SELECT 1's entry
    const aAgain = tokenizeSql('SELECT 1', options);
    expect(aAgain).not.toBe(a); // no longer cached — a fresh (but still correct) tree
  });
});

describe('sqlHover.ts / sqlDiagnostics.ts still resolve correctly across a hover/lint/hover burst', () => {
  const SCHEMA: DdlSchema = {
    tables: [{ name: 'users', columns: [{ name: 'id', type: 'integer' }] }],
  };

  test('one real scan (by the identity test above) still serves every caller correctly', () => {
    const sql = 'SELECT users.id FROM users';
    const source = sqlHoverSource('postgres', SCHEMA);
    expect(source).toBeDefined();
    const pos = sql.indexOf('users.id') + 'users.'.length + 1; // inside "id"

    expect(source?.(sql, pos)).not.toBeNull();
    expect(ddlDiagnostics('postgres', sql, SCHEMA)).toEqual([]);
    expect(source?.(sql, pos)).not.toBeNull();
  });
});
