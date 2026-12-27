const NOW = '2026-01-01T00:00:00.000Z';

export function customScript(id: string, collection: string, sortOrder: number) {
  return {
    id,
    kind: 'script',
    params: [],
    smart: null,
    name: `Job ${id}`,
    command: `echo ${id}`,
    workingDir: '/tmp/demo-repo',
    dirMode: 'fixed',
    useAdeDir: false,
    color: 'green',
    collection,
    schedule: null,
    savedSecrets: [],
    sortOrder,
    createdAt: NOW,
    updatedAt: NOW,
    environment: '',
    mcp: null,
  };
}

export const scriptCollection = (name: string, sortOrder: number) => ({ name, sortOrder });
