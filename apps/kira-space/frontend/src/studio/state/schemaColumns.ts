// Renderer-side store of a container's cached columns. Filled from a view's lifecycle hook, never
// from a CompletionSource or on a keystroke (the language layer never fetches). Lives in state/
// because three view kinds read it and views/<kind>/* may not import each other (biome.json).
import {
  type ColumnMeta,
  decodePath,
  encodePath,
  type PathSegment,
  type RelationColumns,
} from '@shared/domain/tree';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';
import { rowKey, useTreeStore } from '../project/state/tree';
import {
  type DdlColumn,
  type DdlSchema,
  type DdlTable,
  EMPTY_DDL_SCHEMA,
} from '../views/console/ddl';
import { useConnectionsStore } from './connections';

const RELATION_CONTAINER_KINDS = new Set(['database', 'schema']);

/** Resolves the container for a console opened at the connection root (path === ''). SQL adapters
 *  resolve an empty path to the connection's configured database, so it is not scope-less. Uses
 *  tree children already loaded, no IPC. Order:
 *  1. root database node with `detail === "connected"` (postgres, mysqlfamily);
 *  2. root database node named like the record's `database` field (ClickHouse);
 *  3. the only root database node (SQLite: `database` is a file path, node is "main");
 *  4. postgres only: `schema:public` among its children, else the sole non-system schema, else
 *     null: SchemaColumns requires database:X/schema:Y exactly.
 *  Null when nothing resolves. Reactive on treeStore.children, so a console opened before the
 *  connection was expanded warms once the user expands it. */
function rootContainerPathFor(connectionId: string): string | null {
  const treeStore = useTreeStore();
  const roots = treeStore.children[rowKey(connectionId, '')];
  if (!roots || roots.length === 0) return null;
  const databases = roots.filter((n) => n.kind === 'database');
  if (databases.length === 0) return null;

  const record = useConnectionsStore().connectionRecord(connectionId);
  const dbNode =
    databases.find((n) => n.detail === 'connected') ??
    databases.find((n) => n.name === record?.database) ??
    (databases.length === 1 ? databases[0] : undefined);
  if (!dbNode) return null;

  const dbSegment: PathSegment = { kind: 'database', name: dbNode.name };
  if (record?.kind !== 'postgres') return encodePath([dbSegment]);

  // Postgres rejects a database-only path, so resolve only once the schema is unambiguous.
  const schemas = (treeStore.children[rowKey(connectionId, encodePath([dbSegment]))] ?? []).filter(
    (n) => n.kind === 'schema',
  );
  const schemaNode =
    schemas.find((n) => n.name === 'public') ?? (schemas.length === 1 ? schemas[0] : undefined);
  if (!schemaNode) return null;
  return encodePath([dbSegment, { kind: 'schema', name: schemaNode.name }]);
}

/** Walks a path back to the last database:/schema: segment, the container completion.ts's
 *  consoleRelationNames resolves relation names against. A path with no such segment falls to
 *  rootContainerPathFor only at the connection root (path === ''); otherwise null. */
export function containerPathFor(connectionId: string, path: string): string | null {
  let segments: PathSegment[];
  try {
    segments = decodePath(connectionId, path).segments;
  } catch {
    return null;
  }
  for (let i = segments.length - 1; i >= 0; i--) {
    if (RELATION_CONTAINER_KINDS.has(segments[i]?.kind ?? '')) {
      return encodePath(segments.slice(0, i + 1));
    }
  }
  return path === '' ? rootContainerPathFor(connectionId) : null;
}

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
  // Keyed by rowKey(connectionId, containerPath) — the SAME key project/state/tree.ts uses for its
  // own children cache, so the two never disagree about what "this container" means.
  const state = reactive({
    byContainer: {} as Record<string, RelationColumns[]>,
  });

  const pendingLoads = new Set<string>();

  // Bumped by dropSchemaColumns per connection. The ConsoleView.vue watch reads it as a third
  // source: its other sources (connectionId, containerPath) do not change on invalidation.
  const generation = reactive<Record<string, number>>({});

  /** Read by ConsoleView.vue's warm-on-container watch. */
  function generationFor(connectionId: string): number {
    return generation[connectionId] ?? 0;
  }

  /** Idempotent, single-flight, fire-and-forget. Resolves from the Go-side cache when cached; no-op
   *  when the container is loaded or in flight. */
  async function ensureSchemaColumns(connectionId: string, containerPath: string): Promise<void> {
    const key = rowKey(connectionId, containerPath);
    if (state.byContainer[key] || pendingLoads.has(key)) return;
    pendingLoads.add(key);
    // Checked after the await: a drop landing mid-flight must not be undone by the stale result
    // (the guard above would treat it as loaded).
    const startGeneration = generationFor(connectionId);
    try {
      const result = await control.treeSchemaColumns(connectionId, containerPath);
      if (generationFor(connectionId) !== startGeneration) return;
      state.byContainer[key] = result.relations;
    } catch {
      // Best effort: a failure must not block reading rows or opening a console.
      // Not memoized as `[]`: the guard above treats `[]` as loaded, so a transient failure (e.g.
      // Disconnected while a console restores before connecting) would stick empty forever.
      // Leaving it unset costs nothing: the generation bump retries on every drop or reconnect.
    } finally {
      pendingLoads.delete(key);
    }
  }

  /** Raw cached relations for a container, fed to sqlCompletionSources' `cached` parameter. A
   *  lookup returning [] on a miss, never a fetch. */
  function cachedRelationsFor(
    connectionId: string,
    containerPath: string,
  ): readonly RelationColumns[] {
    return state.byContainer[rowKey(connectionId, containerPath)] ?? [];
  }

  /** Cached columns projected into the DdlSchema shape that completion, diagnostics and hover
   *  share. A hand-authored document that declares any table wins wholesale, never merged
   *  table-by-table with the cache; the cache only fills an empty document. */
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

  /** Drops cached columns for every container (containerPath omitted) or one. Called on reconnect
   *  and by project/state/tree.ts's explicit refresh actions so completion, diagnostics and hover
   *  do not offer the previous column set. */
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

  /** Rides the broadcast project/state/tree.ts listens to for metadata invalidation. */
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
