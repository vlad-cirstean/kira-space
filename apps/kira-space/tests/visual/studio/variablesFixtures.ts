import type { ControlSnapshot } from '../../ipc/support/types';
import { savedHttpRequest } from '../../ui/studio/support/apiMode';
import { IPC } from '../../ui/support/ipcChannels';

export const NOW = '2026-01-01T00:00:00Z';
export const COL = 'col-1';
export const STAGING = 'env-staging';
export const LOCAL = 'env-local';

export const row = (
  scope: string,
  ownerId: string,
  name: string,
  over: Record<string, unknown> = {},
) => ({
  id: `${ownerId}-${name}`,
  scope,
  ownerId,
  name,
  value: '',
  isSecret: false,
  secretSet: false,
  sortOrder: 0,
  description: '',
  ...over,
});
export const env = (id: string, name: string, order: number, isActive: boolean, color: string) => ({
  id,
  name,
  sortOrder: order,
  isActive,
  color,
  description: '',
  file: `${name.toLowerCase()}.environment.yaml`,
});

const ITEM = {
  id: 'item-1',
  collectionId: COL,
  parentId: null,
  kind: 'request',
  name: 'List orders',
  sortOrder: 0,
  protocol: 'http',
  method: 'GET',
  url: 'https://{{base_url}}/orders?page={{page_size}}&key={{missing_key}}',
  createdAt: NOW,
  updatedAt: NOW,
};

/** One collection with an unresolved request and two environments, Local in `localColor`. */
export const variablesControl = (localColor: string): ControlSnapshot[] => [
  {
    channel: IPC.collectionsList,
    response: {
      collections: [
        {
          id: COL,
          name: 'Orders API',
          file: 'orders-api.collection.yaml',
          environment: '',
          sortOrder: 0,
          createdAt: NOW,
          updatedAt: NOW,
        },
      ],
      items: [ITEM],
    },
  },
  {
    channel: IPC.collectionsGetRequest,
    response: savedHttpRequest(ITEM.url),
  },
  {
    channel: IPC.variablesListEnvironments,
    response: [
      env(STAGING, 'Staging', 0, true, 'green'),
      env(LOCAL, 'Local', 1, false, localColor),
    ],
  },
  {
    channel: IPC.variablesList,
    args: { scope: 'collection', ownerId: COL },
    response: [
      row('collection', COL, 'base_url', { value: 'api.example.com', description: 'API root' }),
      row('collection', COL, 'page_size', { value: '20' }),
    ],
  },
  {
    channel: IPC.variablesList,
    args: { scope: 'environment', ownerId: STAGING },
    response: [
      row('environment', STAGING, 'base_url', { value: 'staging.example.com' }),
      row('environment', STAGING, 'token', { isSecret: true, secretSet: true }),
    ],
  },
  {
    channel: IPC.variablesList,
    args: { scope: 'environment', ownerId: LOCAL },
    response: [
      row('environment', LOCAL, 'base_url', { value: 'localhost:8080' }),
      row('environment', LOCAL, 'token', { isSecret: true }),
    ],
  },
];
