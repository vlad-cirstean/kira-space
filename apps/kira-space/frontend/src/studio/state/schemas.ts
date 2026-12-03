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

// Each connection's pasted DDL document, app-wide, keyed by connectionId; no saved document means no entry. The text lives in TanStack Query's cache: ensureQueryData's in-flight dedupe covers concurrent loads and a rejection is not cached.
export function schemaQueryKey(connectionId: string): readonly ['schema', string] {
  return ['schema', connectionId] as const;
}

// Per-connection counter bumped by every authoritative write into the schema query cache (saveDdl, applyRemote, via commitDdl), so schemaQueryOptions's queryFn can tell a stale in-flight fetch from a fresh one.
// "Prefer whatever's cached" made a remote push permanently invisible: applyRemote's refetch re-returned the old value.
const writeGeneration = new Map<string, number>();

/** Writes `ddl` into the query cache and bumps the write generation, so a queryFn fetch already in flight (captured generation) knows its result is stale and does not overwrite this write. */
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
      // A local saveDdl or remote applyRemote committed into the cache while this fetch was in flight: that write is newer than this response, so keep it.
      if ((writeGeneration.get(connectionId) ?? 0) !== generation) {
        return queryClient.getQueryData<string>(schemaQueryKey(connectionId)) ?? ddl;
      }
      return ddl;
    },
  };
}

/** Memoised per connectionId; Query's in-flight dedupe means one fetch per connection per session, shared with any component's `useQuery` for the same key. */
export function ensureDdl(connectionId: string): Promise<string> {
  return queryClient.ensureQueryData(schemaQueryOptions(connectionId));
}

/** SchemaDialog.vue's Save: writes into the cache entry ensureDdl reads, via commitDdl, so a save during an in-flight fetch is picked up, not clobbered. A plain function (not only a `mutationFn`) so it is callable outside a component. */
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

// Memoised per connectionId and keyed by the raw text: a cheap `===` against the one string per connection the caller holds, so a console keystroke never re-parses the DDL.
const parsedCache = new Map<string, { text: string; schema: DdlSchema }>();

/** The parsed DdlSchema for the connection's DDL `text`; empty when there is none or `dialect` is undefined (non-SQL consoles never call this). Takes `text` from the caller's query read, so this stays a plain memoised parse. */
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

// project/ (SchemaDialog.vue, menus.ts) must not import views/: these four wrappers are its dispatch into the SQL surface (views/shared/sqlIdent.ts, views/console/ddl.ts, views/console/sqlKeywordCompletion.ts), as state/viewCommands.ts does for other project/ callers.

/** undefined for a kind with no SQL surface: SchemaDialog.vue's guard for whether a connection has a DDL document, and MonacoHost.vue's `sql-dialect` prop. */
export function schemaDialectFor(kind: ConnectionKind | undefined): SqlDialect | undefined {
  return sqlDialectFor(kind);
}

/** SchemaDialog.vue passes `:autocomplete="true"` with no `completionSources`, and MonacoHost.vue's `override`-shaped prop has no implicit keyword fallback, so this is that keyword/type source. Undefined for a kind with no SQL surface, as `schemaDialectFor`. */
export function sqlKeywordCompletionSourceFor(
  kind: ConnectionKind | undefined,
): EditorCompletionSource | undefined {
  const dialect = sqlDialectFor(kind);
  return dialect && sqlKeywordCompletionSource(dialect);
}

/** the live parse summary — "N tables, M columns", or an explanatory line when nothing was
 *  recognised; null while there's nothing to summarise yet (empty text, or no SQL dialect). */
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
  // The push carries the fresh DDL, so write it into the cache (via commitDdl) instead of invalidate and refetch, which hit schemaQueryOptions's "prefer cache" guard and never moved the cache forward.
  // An active observer picks it up; commitDdl's generation bump also protects the write from an in-flight fetch.
  commitDdl(ddl.connectionId, ddl.ddl);
}

let unsubscribeChanged: (() => void) | null = null;
let unsubscribeConnectionsChanged: (() => void) | null = null;

// A document lives as long as its connection (nothing here evicts on disconnect, unlike project/state/tree.ts), so the only cleanup is dropping a deleted connection's entry.
export function initSchemaSync(): void {
  unsubscribeChanged?.();
  unsubscribeChanged = control.onSchemaChanged(applyRemote);

  unsubscribeConnectionsChanged?.();
  unsubscribeConnectionsChanged = control.onConnectionsChanged((records) => {
    const liveIds = new Set(records.map((r) => r.id));
    for (const query of queryClient.getQueryCache().findAll({ queryKey: ['schema'] })) {
      const id = query.queryKey[1] as string;
      if (!liveIds.has(id)) {
        // ParsedCache is keyed on connectionId too: measured ~521 KiB per stale entry left behind without this.
        queryClient.removeQueries({ queryKey: query.queryKey });
        parsedCache.delete(id);
      }
    }
  });
}
