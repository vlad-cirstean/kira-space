import type { ControlSnapshot } from '../../ipc/support/types';
import { connectionCreateArgs } from '../../ui/studio/support/connect';
import {
  APP_CHILDREN,
  APP_PATH,
  connectAndExpandControl,
  postgresConnectionSummary,
} from '../../ui/studio/support/postgresFixture';
import { IPC } from '../../ui/support/ipcChannels';

/** A "Perf DB" connection whose one schema holds `tables` more tables. */
export function largeSchemaControl(connectionId: string, tables: number): ControlSnapshot[] {
  const nodes = [
    ...APP_CHILDREN,
    ...Array.from({ length: tables }, (_, i) => ({
      kind: 'table' as const,
      name: `bulk_table_${String(i).padStart(5, '0')}`,
      path: `${APP_PATH}/table:bulk_table_${i}`,
      hasChildren: false,
      detail: `~${i} rows`,
    })),
  ];
  return [
    { channel: IPC.connectionsList, response: [] },
    {
      channel: IPC.connectionsCreate,
      args: connectionCreateArgs('Perf DB', 'cyan'),
      response: postgresConnectionSummary(connectionId, 'Perf DB', 'cyan'),
    },
    ...connectAndExpandControl(connectionId).map((snap) =>
      snap.channel === IPC.treeChildren && (snap.args as { path?: string })?.path === APP_PATH
        ? { ...snap, response: { nodes, source: 'server', truncated: false } }
        : snap,
    ),
  ];
}
