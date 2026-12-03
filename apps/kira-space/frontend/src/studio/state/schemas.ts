import type { ConnectionKind } from '@shared/domain/connection';
import type { ConnectionDdl } from '@shared/domain/schema';
import { useMutation } from '@tanstack/vue-query';
import { t } from '@theme/i18n';
import { queryClient } from '@workbench/state/queryClient';
import { defineStore } from 'pinia';
import { reactive, toRefs } from 'vue';
import { control } from '../bridge/control';
import type { EditorCompletionSource } from '../editor/completion';
import { type DdlSchema, EMPTY_DDL_SCHEMA, parseDdl } from '../views/console/ddl';
import { sqlKeywordCompletionSource } from '../views/console/sqlKeywordCompletion';
import { type SqlDialect, sqlDialectFor } from '../views/shared/sqlIdent';

// Each connection's pasted DDL, app-wide by connectionId, cached in TanStack Query: in-flight
// dedupe covers concurrent loads; a rejection is not cached.
export function schemaQueryKey(connectionId: string): readonly ['schema', string] {
  return ['schema', connectionId] as const;
}

// Per-connection counter bumped by each authoritative schema cache write, so queryFn can tell a
// stale in-flight fetch from a fresh one.
const writeGeneration = new Map<string, number>();

/** Writes `ddl` into the cache and bumps the generation so an in-flight fetch knows it is stale. */
function commitDdl(connectionId: string, ddl: string): void {
  queryClient.setQueryData(schemaQueryKey(connectionId), ddl);
  writeGeneration.set(connectionId, (writeGeneration.get(connectionId) ?? 0) + 1);
}

export function schemaQueryOptions(connectionId: string): {
  queryKey: readonly ['schema', string];
  queryFn: () => Promise<string>;
} {
  return {
    queryKey: schemaQueryKey(connectionId),
    queryFn: async () => {
      const generation = writeGeneration.get(connectionId) ?? 0;
      const ddl = await control.schemaGet(connectionId).then((r) => r.ddl);
      // A save or remote push committed during this fetch is newer than the response: keep it.
      if ((writeGeneration.get(connectionId) ?? 0) !== generation) {
        return queryClient.getQueryData<string>(schemaQueryKey(connectionId)) ?? ddl;
      }
      return ddl;
    },
  };
}

/**
 * Memoised per connectionId; in-flight dedupe means one fetch per connection, shared with
 * `useQuery` on the key.
 */
export function ensureDdl(connectionId: string): Promise<string> {
  return queryClient.ensureQueryData(schemaQueryOptions(connectionId));
}

/**
 * SchemaDialog.vue's Save: writes via commitDdl so an in-flight fetch cannot clobber it; plain
 * function, callable outside components.
 */
export async function saveDdl(connectionId: string, ddl: string): Promise<string> {
  const result = await control.schemaSet(connectionId, ddl);
  commitDdl(connectionId, result.ddl);
  return result.ddl;
}

export function useSaveDdlMutation() {
  return useMutation({
    mutationFn: ({ connectionId, ddl }: { connectionId: string; ddl: string }) =>
      saveDdl(connectionId, ddl),
  });
}

export const useSchemaDialogStore = defineStore('schemaDialog', () => {
  const dialog = reactive({
    open: false,
    connectionId: null as string | null,
  });

  function openSchemaDialog(connectionId: string): void {
    dialog.open = true;
    dialog.connectionId = connectionId;
  }

  function closeSchemaDialog(): void {
    dialog.open = false;
    dialog.connectionId = null;
  }

  return { ...toRefs(dialog), openSchemaDialog, closeSchemaDialog };
});

// Memoised per connectionId and keyed by raw text, so a console keystroke never re-parses the DDL.
const parsedCache = new Map<string, { text: string; schema: DdlSchema }>();

/** Parsed DdlSchema for the connection's DDL `text`; empty with no text or undefined `dialect`. */
export function ddlSchemaFor(
  connectionId: string,
  text: string | undefined,
  dialect: SqlDialect | undefined,
): DdlSchema {
  if (!text || !dialect) return EMPTY_DDL_SCHEMA;
  const cached = parsedCache.get(connectionId);
  if (cached?.text === text) return cached.schema;
  const schema = parseDdl(dialect, text);
  parsedCache.set(connectionId, { text, schema });
  return schema;
}

// project/ must not import views/: these four wrappers dispatch into the SQL surface, as
// state/viewCommands.ts does.

/**
 * undefined for a kind with no SQL surface: SchemaDialog.vue's guard and MonacoHost.vue's
 * `sql-dialect` prop.
 */
export function schemaDialectFor(kind: ConnectionKind | undefined): SqlDialect | undefined {
  return sqlDialectFor(kind);
}

/**
 * MonacoHost.vue's `override`-shaped prop has no keyword fallback, so this is the keyword/type
 * source; undefined without a SQL surface.
 */
export function sqlKeywordCompletionSourceFor(
  kind: ConnectionKind | undefined,
): EditorCompletionSource | undefined {
  const dialect = sqlDialectFor(kind);
  return dialect && sqlKeywordCompletionSource(dialect);
}

/**
 * Live parse summary ("N tables, M columns" or an explanation); null while nothing to summarise.
 */
export function ddlParseSummary(kind: ConnectionKind | undefined, text: string): string | null {
  if (!text.trim()) return null;
  const dialect = sqlDialectFor(kind);
  if (!dialect) return null;
  const schema = parseDdl(dialect, text);
  if (schema.tables.length === 0) return t('studio.project.schemaDialog.noTables.status');
  const columns = schema.tables.reduce((n, table) => n + table.columns.length, 0);
  return t('common.commaPair.label', {
    first: t('studio.project.schemaDialog.tables.status', { count: schema.tables.length }),
    second: t('studio.grid.columnCount.status', { count: columns }),
  });
}

function applyRemote(ddl: ConnectionDdl): void {
  // The push carries the fresh DDL: write it via commitDdl, since invalidate and refetch hit the
  // "prefer cache" guard and never advanced the cache.
  commitDdl(ddl.connectionId, ddl.ddl);
}

let unsubscribeChanged: (() => void) | null = null;
let unsubscribeConnectionsChanged: (() => void) | null = null;

// A document lives as long as its connection; the only cleanup is dropping a deleted connection's
// entry.
export function initSchemaSync(): void {
  unsubscribeChanged?.();
  unsubscribeChanged = control.onSchemaChanged(applyRemote);

  unsubscribeConnectionsChanged?.();
  unsubscribeConnectionsChanged = control.onConnectionsChanged((records) => {
    const liveIds = new Set(records.map((r) => r.id));
    for (const query of queryClient.getQueryCache().findAll({ queryKey: ['schema'] })) {
      const id = query.queryKey[1] as string;
      if (!liveIds.has(id)) {
        // ParsedCache is keyed on connectionId too: ~521 KiB per stale entry otherwise.
        queryClient.removeQueries({ queryKey: query.queryKey });
        parsedCache.delete(id);
      }
    }
  });
}
