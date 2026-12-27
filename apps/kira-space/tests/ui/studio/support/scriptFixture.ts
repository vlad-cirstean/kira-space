const BASE = {
  id: 'script-1',
  kind: 'script',
  params: [
    {
      name: 'topic',
      type: 'text',
      options: [],
      default: [],
      required: false,
      secret: false,
    },
  ],
  smart: null,
  name: 'Build all',
  command: 'make build {topic}',
  workingDir: '',
  dirMode: 'kira',
  useAdeDir: false,
  color: 'blue',
  collection: '',
  sortOrder: 0,
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
  schedule: null as unknown,
  environment: '',
  mcp: null,
  savedSecrets: [],
};

/** A `CustomScript` wire record: a `script` kind with one text param `topic`. */
export function customScript(overrides: Partial<typeof BASE> & { schedule?: unknown } = {}) {
  return { ...BASE, ...overrides };
}
