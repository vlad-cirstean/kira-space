// Settings panes with rows, fed by invented fixtures, for the look compare. No committed picture.
import { defaultSettings } from '../support/appConstants';
import { expect, look, studioTest as test } from '../ui/fixtures';
import { openSettings } from '../ui/studio/support/settings';
import { contract } from '../ui/support/contract';
import { IPC } from '../ui/support/ipcChannels';

const connection = (i: number, over: object = {}) => ({
  id: `conn-${i}`,
  name: `orders-${i}`,
  kind: 'postgres',
  color: 'none',
  mode: 'fields',
  readOnly: false,
  host: 'db.example.test',
  port: 5432,
  database: 'orders',
  username: null,
  uri: null,
  options: {},
  preconnect: null,
  preconnectSidecar: false,
  sortOrder: i,
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
  file: `orders-${i}.yaml`,
  ...over,
});

const CONNECTIONS = [
  connection(1, {
    mcpEnabled: true,
    mcpDescription: 'Orders of the sample shop.\nSecond line.',
    mcpReview: { read: 'review', write: 'review', ddl: 'review', masked: 'inherit' },
  }),
  connection(2, {
    name: 'a connection with a long name that runs on past the width of the settings pane row',
    mcpEnabled: true,
    mcpAutoExplain: false,
    mcpReview: { read: 'send', write: 'review', ddl: 'inherit', masked: 'inherit' },
  }),
  connection(3, { file: '' }),
  ...[4, 5, 6, 7, 8].map((i) => connection(i)),
];

const script = (id: string, name: string, access: object | null) => ({
  id,
  kind: 'script',
  params: [],
  smart: null,
  name,
  command: 'echo sample',
  workingDir: '/home/test/demo',
  dirMode: 'fixed',
  useAdeDir: false,
  color: 'green',
  collection: '',
  schedule: null,
  savedSecrets: [],
  sortOrder: 0,
  createdAt: '2026-01-01T00:00:00.000Z',
  updatedAt: '2026-01-01T00:00:00.000Z',
  environment: '',
  mcp: access && { description: '', timeout: '', ...access },
});

const SCRIPTS = [
  script('seed', 'Seed sample data', { enabled: true, run: 'allow', mode: 'short' }),
  script('serve', 'Serve the docs', { enabled: true, run: 'prompt', mode: 'long' }),
  script('lint', 'Lint', null),
];

const source = { client: 'claude-code', kind: 'user', mcp: 'exec', tool: 'exec' };
const kept = (name: string, at: number, over: object) => ({
  id: `kv_${name}`,
  name,
  type: 'string',
  secret: false,
  bytes: 5,
  items: 0,
  origin: 'https://api.example.test',
  preview: '',
  previewTruncated: false,
  scopeLabel: 'External clients',
  source: { ...source, request: 'GET https://api.example.test/users' },
  createdAt: new Date(Date.now() - at * 60_000).toISOString(),
  expiresAt: new Date(Date.now() + (60 - at) * 60_000 + 30_000).toISOString(),
  ...over,
});

const keptList = () => ({
  retentionMinutes: 60,
  entries: [
    kept('word', 1, { preview: 'hello' }),
    kept('token', 2, { secret: true }),
    kept('ids', 3, {
      type: 'list',
      items: 800,
      preview: '["c1d0-88ae","7f2b-19cd","9e41-02bb","55aa-7c10","0d93-4f6e","b2c8-11a7"]',
      previewTruncated: true,
    }),
  ],
});

const rules = [
  { action: 'deny', tool: 'kubectl', verbs: ['delete'], targets: ['ctx/prod-*'], effects: ['*'] },
  { action: 'allow', tool: 'kubectl', verbs: ['*'], targets: ['ctx/dev'], effects: ['read'] },
  {
    action: 'ask',
    tool: 'curl',
    verbs: ['POST', 'PUT'],
    targets: ['https://api.example.test/*', 'https://staging.example.test/*'],
    effects: ['write', 'destructive'],
  },
];

const cases = [
  { section: 'Studio MCP connections', name: 'connections', row: 'db-mcp-connections-list' },
  { section: 'Studio MCP scripts', name: 'scripts', row: 'db-mcp-scripts-list' },
  { section: 'Studio MCP variables', name: 'variables', row: 'settings-kept-list' },
  { section: 'Studio MCP exec', name: 'exec-rules', row: 'settings-exec-rules-curl' },
  {
    section: 'Studio MCP exec',
    name: 'exec-rules-kubectl',
    row: 'settings-exec-rules-add-kubectl',
  },
] as const;

for (const { section, name, row } of cases) {
  test(`settings rows: ${name}`, async ({ relaunch }) => {
    const { window } = await relaunch({
      control: [
        {
          channel: IPC.settingsGetAll,
          response: {
            ...defaultSettings,
            dbMcp: { ...defaultSettings.dbMcp, execTool: true, execRules: rules },
          },
        },
        { channel: IPC.connectionsList, response: CONNECTIONS },
        {
          channel: IPC.customScriptsList,
          response: { dir: '/home/test/runs', scripts: SCRIPTS },
        },
        { channel: IPC.keptList, response: keptList() },
        { channel: IPC.dbMcpExecTools, response: contract<unknown>('dbmcp-exec', 'cliList') },
      ],
    });
    await openSettings(window);
    await window.click(`[data-testid="settings-section-${section}"]`);
    const list = window.locator(`[data-testid="${row}"]`);
    await expect(list).toBeAttached();
    await list.scrollIntoViewIfNeeded();
    await look(window.locator('[data-testid="settings-dialog"]'), `${name}.png`, {
      picture: false,
    });
  });
}

test('settings rows: row density preview', async ({ relaunch }) => {
  const { window } = await relaunch();
  await openSettings(window);
  await window.locator('[data-testid="settings-row-coloring"]').scrollIntoViewIfNeeded();
  await look(window.locator('[data-testid="settings-dialog"]'), 'density.png', { picture: false });
});
