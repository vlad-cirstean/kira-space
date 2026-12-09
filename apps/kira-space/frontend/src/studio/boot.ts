import { provideEnvironments } from '../environments/seam';
import { pinia } from '../state/pinia';
import { initApiDataSync } from './api/state/apiQueries';
import { useTreeStore } from './project/state/tree';
import { useCacheStatsStore } from './state/cacheStats';
import { initConnectionConfigSync } from './state/connectionConfig';
import { useConnectionsStore } from './state/connections';
import { useDbMcpStore } from './state/dbmcp';
import { initMaskRulesSync, loadMaskRuleCounts } from './state/maskRules';
import { initSavedQueriesSync } from './state/savedQueriesSync';
import { useSchemaColumnsStore } from './state/schemaColumns';
import { initSchemaSync } from './state/schemas';

/**
 * Database and API modules need subscriptions live before panels mount. Each is idempotent and
 * needs no data, so it runs before hydration.
 */
export function startStudioSync(): void {
  provideEnvironments();
  initApiDataSync();
  initConnectionConfigSync();
  useTreeStore(pinia).initTreeSync();
  initSchemaSync();
  useSchemaColumnsStore(pinia).initSchemaColumnsSync();
  initMaskRulesSync();
  initSavedQueriesSync();
  useCacheStatsStore(pinia).initCacheStats();
}

/** The database and API modules' own boot state. Joins the shell's critical hydrate group. */
export function hydrateStudio(): Promise<unknown[]> {
  return Promise.all([
    useConnectionsStore(pinia).hydrateConnections(),
    loadMaskRuleCounts(),
    useDbMcpStore(pinia).hydrateDbMcp(),
  ]);
}
