import { createOpLogStore } from '@workbench/state/createOpLogStore';
import { control } from '../bridge/control';
import { useConnectionsStore } from '../studio/state/connections';
import type { SpaceOpRecord } from './opsDomain';

// Shared op-log store. Background reads arrive batched, hidden until the toggle. Filter matches
// repo, origin, module, subject; facet filters by module.
export const DB_FACET_PREFIX = 'database:';

function opFacet(r: SpaceOpRecord): string {
  return r.module === 'database' ? `${DB_FACET_PREFIX}${r.connectionId ?? ''}` : r.module;
}

export const useOpsStore = createOpLogStore<SpaceOpRecord>({
  control: {
    recent: (limit) => control.opsRecent(limit),
    onUpdate: (cb) => control.onOpUpdate(cb),
    onBatch: (cb) => control.onOpBatch(cb),
    cancel: (id) => control.opsCancel(id),
  },
  background: (r) => r.background,
  facet: opFacet,
  searchText: (r) =>
    `${r.repoName} ${r.source} ${r.module} ${r.subject} ${
      useConnectionsStore().connectionRecord(r.connectionId)?.name ?? ''
    }`,
});
