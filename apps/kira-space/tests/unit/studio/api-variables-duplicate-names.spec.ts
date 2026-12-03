// Three code paths resolve a duplicate variable name within one scope and must agree on which one
// wins.
import { describe, expect, test } from 'bun:test';
import type { ApiVariable } from '@shared/domain/variables';
import { mergeVariableRows } from '../../../frontend/src/studio/api/state/variables';

function variable(overrides: Partial<ApiVariable>): ApiVariable {
  return {
    id: 'id',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'token',
    value: 'value',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
    ...overrides,
  };
}

describe('mergeVariableRows duplicate-name resolution (D12)', () => {
  test('a duplicate name within one scope resolves first-wins by sort_order', () => {
    const collectionRows = [
      variable({
        id: 'v1',
        ownerId: 'col-dup-1',
        name: 'token',
        value: 'first-value',
        sortOrder: 0,
      }),
      variable({
        id: 'v2',
        ownerId: 'col-dup-1',
        name: 'token',
        value: 'second-value',
        sortOrder: 1,
      }),
    ];

    const { values } = mergeVariableRows(collectionRows, []);

    expect(values.token).toBe('first-value');
  });

  test('environment still overrides collection for the same name, despite within-scope first-wins', () => {
    const collectionRows = [
      variable({ id: 'c1', ownerId: 'col-dup-2', name: 'token', value: 'collection-value' }),
    ];
    const environmentRows = [
      variable({
        id: 'e1',
        scope: 'environment',
        ownerId: 'env-dup-2',
        name: 'token',
        value: 'env-value',
      }),
    ];

    const { values } = mergeVariableRows(collectionRows, environmentRows);

    expect(values.token).toBe('env-value');
  });
});
