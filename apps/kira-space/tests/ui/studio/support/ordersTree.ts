const NOW = '2026-01-01T00:00:00.000Z';

/** A folder with one request, and a second request beside the folder. */
export function ordersTree(file: string) {
  return {
    collections: [
      {
        id: 'col-1',
        name: 'Orders API',
        file,
        sortOrder: 0,
        createdAt: NOW,
        updatedAt: NOW,
        environment: '',
      },
    ],
    items: [
      {
        id: 'item-folder',
        collectionId: 'col-1',
        parentId: null,
        kind: 'folder',
        name: 'Orders',
        sortOrder: 0,
        method: '',
        url: '',
        createdAt: NOW,
        updatedAt: NOW,
        protocol: 'http',
      },
      {
        id: 'item-create',
        collectionId: 'col-1',
        parentId: 'item-folder',
        kind: 'request',
        name: 'Create order',
        sortOrder: 0,
        method: 'POST',
        url: 'https://api.example.com/v2/orders',
        createdAt: NOW,
        updatedAt: NOW,
        protocol: 'http',
      },
      {
        id: 'item-health',
        collectionId: 'col-1',
        parentId: null,
        kind: 'request',
        name: 'Health check',
        sortOrder: 1,
        method: 'GET',
        url: 'https://api.example.com/healthz',
        createdAt: NOW,
        updatedAt: NOW,
        protocol: 'http',
      },
    ],
  };
}
