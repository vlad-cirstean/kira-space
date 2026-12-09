// Cached-columns store, filled from view lifecycle hooks, never keystrokes. In state/ because three
// view kinds read it.
import type { ColumnMeta, RelationColumns } from '@shared/domain/tree';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';
import { rowKey } from '../project/rowKey';
import {
  type DdlColumn,
  type DdlSchema,
  type DdlTable,
  EMPTY_DDL_SCHEMA,
} from '../views/console/ddl';

function toDdlColumn(col: ColumnMeta): DdlColumn {
  return {
    name: col.name,
    type: col.dataType,
    primaryKey: col.isPrimaryKey || undefined,
    notNull: col.nullable ? undefined : true,
    description: col.comment ?? undefined,
  };
}

function ddlSchemaFromCached(relations: readonly RelationColumns[]): DdlSchema {
  const tables: DdlTable[] = relations.map((rc) => ({
    name: rc.name,
    isView: rc.kind === 'table' ? undefined : true,
    columns: rc.columns.map(toDdlColumn),
  }));
  return { tables };
}

export const useSchemaColumnsStore = defineStore('schemaColumns', () => {
  // Keyed by rowKey(connectionId, containerPath), like tree.ts's children cache, so both agree on
  // "this container".
  const state = reactive({
    byContainer: {} as Record<string, RelationColumns[]>,
  });

  const pendingLoads = new Set<string>();

  // Bumped by dropSchemaColumns per connection: the ConsoleView.vue watch needs it, as its other
  // sources do not change on invalidation.
  const generation = reactive<Record<string, number>>({});

  /** Read by ConsoleView.vue's warm-on-container watch. */
  function generationFor(connectionId: string): number {
    return generation[connectionId] ?? 0;
  }

  /**
   * Idempotent, single-flight, fire-and-forget; no-op when the container is loaded or in flight.
   */
  async function ensureSchemaColumns(connectionId: string, containerPath: string): Promise<void> {
    const key = rowKey(connectionId, containerPath);
    if (state.byContainer[key] || pendingLoads.has(key)) return;
    pendingLoads.add(key);
    // Checked after the await: a drop landing mid-flight must not be undone by the stale result.
    const startGeneration = generationFor(connectionId);
    try {
      const result = await control.treeSchemaColumns(connectionId, containerPath);
      if (generationFor(connectionId) !== startGeneration) return;
      state.byContainer[key] = result.relations;
    } catch {
      // Best effort. Not memoized as `[]`, which the guard above treats as loaded: a transient
      // failure would stick empty.
    } finally {
      pendingLoads.delete(key);
    }
  }

  /**
   * Raw cached relations for sqlCompletionSources' `cached` parameter; `[]` on a miss, never a
   * fetch.
   */
  function cachedRelationsFor(
    connectionId: string,
    containerPath: string,
  ): readonly RelationColumns[] {
    return state.byContainer[rowKey(connectionId, containerPath)] ?? [];
  }

  /**
   * Cached columns in the DdlSchema shape. A hand-authored document declaring any table wins; the
   * cache fills only an empty one.
   */
  function effectiveSchema(
    connectionId: string,
    containerPath: string,
    document: DdlSchema,
  ): DdlSchema {
    if (document.tables.length > 0) return document;
    const cached = cachedRelationsFor(connectionId, containerPath);
    if (cached.length === 0) return EMPTY_DDL_SCHEMA;
    return ddlSchemaFromCached(cached);
  }

  /**
   * Drops cached columns for every container or one; on reconnect and tree refresh so completion
   * does not offer the previous set.
   */
  function dropSchemaColumns(connectionId: string, containerPath?: string): void {
    generation[connectionId] = (generation[connectionId] ?? 0) + 1;
    if (containerPath !== undefined) {
      delete state.byContainer[rowKey(connectionId, containerPath)];
      return;
    }
    const prefix = rowKey(connectionId, '');
    for (const key of Object.keys(state.byContainer)) {
      if (key.startsWith(prefix)) delete state.byContainer[key];
    }
  }

  let unsubscribeInvalidated: (() => void) | null = null;

  /** Rides the broadcast tree.ts listens to for metadata invalidation. */
  function initSchemaColumnsSync(): void {
    unsubscribeInvalidated?.();
    unsubscribeInvalidated = control.onConnectionMetadataInvalidated((connectionId) => {
      dropSchemaColumns(connectionId);
    });
  }

  return {
    ...toRefs(state),
    ensureSchemaColumns,
    cachedRelationsFor,
    effectiveSchema,
    dropSchemaColumns,
    initSchemaColumnsSync,
    generationFor,
  };
});
