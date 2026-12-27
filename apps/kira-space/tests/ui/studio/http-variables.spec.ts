import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, part, settle, studioTest as test, type UiPage } from '../fixtures';
import { contract, sendAnswer } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import {
  bindActiveEnvironment,
  httpResponse,
  openHttpMode,
  PROD_ENV,
  savedHttpRequest,
} from './support/apiMode';
import {
  collectionRow,
  matrixCell,
  openVariableHistory,
  openVariablesTab,
} from './support/apiRows';
import { acceptConfirm } from './support/dialogs';

// Modelled on credential-reveal.spec.ts: mock the reveal outcome per scenario.

const NOW = '2026-01-01T00:00:00.000Z';

const TREE = {
  collections: [
    {
      id: 'col-1',
      name: 'Orders API',
      file: 'orders-api.yaml',
      environment: 'active',
      sortOrder: 0,
      createdAt: NOW,
      updatedAt: NOW,
    },
  ],
  items: [
    {
      id: 'item-1',
      collectionId: 'col-1',
      parentId: null,
      kind: 'request',
      name: 'Health check',
      sortOrder: 0,
      method: 'GET',
      url: 'https://api.example.com/healthz',
      createdAt: NOW,
      updatedAt: NOW,
      protocol: 'http',
    },
  ],
};
const HEALTH_REQUEST = savedHttpRequest('https://api.example.com/healthz');

async function openVariablesDialog(page: UiPage): Promise<void> {
  await openHttpMode(page);
  await expect(collectionRow(page, 'col-1')).toBeVisible();
  await openVariablesTab(page);
  await expect(page.locator('[data-testid="variables-matrix"]')).toBeVisible();
}

test('a secret is masked, and revealing it is gated', async ({ relaunch }) => {
  const PLAIN = {
    id: 'var-plain',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'host',
    value: 'api.example.com',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
  };
  const SECRET_OK = {
    id: 'var-secret-ok',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'apiKey',
    value: '',
    isSecret: true,
    secretSet: true,
    sortOrder: 1,
    description: '',
  };
  const SECRET_CANCEL = {
    id: 'var-secret-cancel',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'cancelled',
    value: '',
    isSecret: true,
    secretSet: true,
    sortOrder: 2,
    description: '',
  };
  const SECRET_ERROR = {
    id: 'var-secret-error',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'errored',
    value: '',
    isSecret: true,
    secretSet: true,
    sortOrder: 3,
    description: '',
  };

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: TREE },
    {
      channel: IPC.variablesList,
      args: { scope: 'collection', ownerId: 'col-1' },
      response: [PLAIN, SECRET_OK, SECRET_CANCEL, SECRET_ERROR],
    },
    {
      channel: IPC.variablesReveal,
      args: { variableId: 'var-secret-ok', confirmed: false },
      response: { value: null, error: null, outcome: 'confirmation-required' },
    },
    {
      channel: IPC.variablesReveal,
      args: { variableId: 'var-secret-ok', confirmed: true },
      response: { value: 's3cr3t', error: null, outcome: 'revealed' },
    },
    {
      channel: IPC.variablesReveal,
      args: { variableId: 'var-secret-cancel', confirmed: false },
      response: { value: null, error: null, outcome: 'cancelled' },
    },
    {
      channel: IPC.variablesReveal,
      args: { variableId: 'var-secret-error', confirmed: false },
      response: {
        value: null,
        error: 'The stored credential could not be decrypted.',
        outcome: 'error',
      },
    },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await openVariablesDialog(page);

  // Plaintext rows show their value, secret rows are masked; no Reveal call yet.
  await expect(matrixCell(page, 'host', 'col-1')).toContainText('api.example.com');
  await expect(
    matrixCell(page, 'apiKey', 'col-1').locator('[data-slot="masked-value"]'),
  ).toHaveText('••••••••');
  expect(control.log().filter((e) => e.channel === IPC.variablesReveal)).toHaveLength(0);
  for (const entry of control.log()) {
    expect(JSON.stringify(entry)).not.toContain('s3cr3t');
  }

  await page.click('[data-testid="matrix-reveal-apiKey-col-1"]');
  await expect(page.locator('[data-testid="confirm-dialog-message"]')).toHaveText(
    'This variable’s value will be displayed in plain text.',
  );
  await acceptConfirm(page);
  await expect(matrixCell(page, 'apiKey', 'col-1')).toContainText('s3cr3t');
  expect(control.log().filter((e) => e.channel === IPC.variablesReveal)).toHaveLength(2);

  await page.click('[data-testid="matrix-reveal-cancelled-col-1"]');
  await expect(
    matrixCell(page, 'cancelled', 'col-1').locator('[data-slot="masked-value"]'),
  ).toHaveText('••••••••');

  await page.click('[data-testid="matrix-reveal-errored-col-1"]');
  await expect(
    matrixCell(page, 'errored', 'col-1').locator('[data-slot="masked-value"]'),
  ).toHaveText('••••••••');
  await expect(page.locator('[data-testid="variables-error"]')).toContainText(
    'could not be decrypted',
  );
});

test('substitution reaches the wire, and a secret does not', async ({ relaunch }) => {
  const ENV = PROD_ENV;
  const HOST_VAR = {
    id: 'var-host',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'host',
    value: 'api.example.com',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
  };
  const TOKEN_VAR = {
    id: 'var-token',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'token',
    value: '',
    isSecret: true,
    secretSet: true,
    sortOrder: 1,
    description: '',
  };
  const RESPONSE = httpResponse({ elapsedMs: 1, finalUrl: '' });

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.variablesListEnvironments, response: [ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-1' },
      response: [HOST_VAR, TOKEN_VAR],
    },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await openHttpMode(page);
  await page.click('[data-testid="new-request"]');
  await bindActiveEnvironment(page);
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

  await page.fill('[data-testid="http-url"]', 'https://{{host}}/v1/x?k={{missing}}');
  await page.click('[data-testid="http-request-pane-headers"]');
  const firstHeaderRow = page.locator('[data-testid="http-header-row"]').first();
  await firstHeaderRow.locator('[data-testid="http-header-name"]').fill('Authorization');
  await firstHeaderRow.locator('[data-testid="http-header-value"]').fill('Bearer {{token}}');

  const chip = page.locator('[data-testid="http-unresolved-chip"]');
  await expect(chip).toContainText('1 unresolved');
  await chip.hover();
  const tip = page.locator('[data-slot="tooltip-content"]').first();
  await expect(tip).toContainText(/missing/);
  await expect(tip).not.toContainText(/token/);

  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-send-error"]')).toContainText('missing');
  expect(control.log().filter((e) => e.channel === IPC.httpSend)).toHaveLength(0);

  await page.fill('[data-testid="http-url"]', 'https://{{host}}/v1/x?k=1');
  await expect(chip).toHaveCount(0);
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sendCalls = control.log().filter((e) => e.channel === IPC.httpSend);
  expect(sendCalls).toHaveLength(1);
  expect(sendCalls[0].args).toMatchObject({
    url: 'https://api.example.com/v1/x?k=1',
    headers: [{ name: 'Authorization', value: 'Bearer {{token}}' }],
    environmentId: 'env-1',
    collectionId: '',
  });
});

// Backend half: httpflow.TestUnresolvedVariableBlocksSend; Go refuses the same request with the
// same text.
test('an unresolved variable in URL, header and body blocks the send and lists the names', async ({
  relaunch,
}) => {
  const origins = { http: 'http://flow.test' };
  const sent = contract<{
    url: string;
    headers: { name: string; value: string }[];
    body: { raw: string };
  }>('api-http-unresolved', 'args:HttpService.Send', { origins });
  const message = contract<string>('api-http-unresolved', 'error:HttpService.Send');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.httpSend, response: { status: 200 } },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await openHttpMode(page);
  await page.click('[data-testid="new-request"]');
  await bindActiveEnvironment(page);
  await page.fill('[data-testid="http-url"]', sent.url);
  await page.click('[data-testid="http-request-pane-headers"]');
  const row = page.locator('[data-testid="http-header-row"]').first();
  await row.locator('[data-testid="http-header-name"]').fill(sent.headers[0].name);
  await row.locator('[data-testid="http-header-value"]').fill(sent.headers[0].value);
  await page.click('[data-testid="http-request-pane-body"]');
  await page.click('[data-testid="http-body-mode-raw"]');
  await page.locator('[data-testid="http-request-pane"]').locator(part('editor-lines')).click();
  await page.keyboard.insertText(sent.body.raw);

  await expect(page.locator('[data-testid="http-unresolved-chip"]')).toContainText('3 unresolved');
  // Each of the two buttons that open the variables closes them on its second click.
  for (const button of ['http-unresolved-chip', 'http-variables-overview-toggle']) {
    const toggle = page.locator(`[data-testid="${button}"]`);
    await toggle.click();
    await expect(page.locator('[data-testid="request-variables"]')).toBeVisible();
    await toggle.click();
    await settle(page, 'a reopen would draw in the next frame');
    await expect(page.locator('[data-testid="request-variables"]')).toHaveCount(0);
  }
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-send-error"]')).toHaveText(message);
  expect(control.log().filter((e) => e.channel === IPC.httpSend)).toHaveLength(0);
});

test('precedence is environment-over-collection', async ({ relaunch }) => {
  const ENV = PROD_ENV;
  const ENV_REGION = {
    id: 'var-env-region',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'region',
    value: 'us-environment',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
  };
  const COL_REGION = {
    id: 'var-col-region',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'region',
    value: 'us-collection',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
  };
  const RESPONSE = httpResponse({ elapsedMs: 1, finalUrl: '' });

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: TREE },
    // The list is re-fetched after the collection is bound off.
    {
      channel: IPC.collectionsList,
      response: { ...TREE, collections: [{ ...TREE.collections[0], environment: 'off' }] },
    },
    // Go answers per binding: the environment's value, then the collection's once bound off.
    ...['us-environment', 'us-collection'].map((value) => ({
      channel: IPC.environmentsEffective,
      args: { collectionId: 'col-1', environmentId: 'env-1' },
      response: [
        {
          name: 'region',
          value,
          isSecret: false,
          secretSet: false,
          description: '',
          source: value === 'us-environment' ? 'environment' : 'collection',
        },
      ],
    })),
    {
      channel: IPC.collectionsSetEnvironment,
      args: { collectionId: 'col-1', binding: 'off' },
      response: null,
    },
    { channel: IPC.collectionsGetRequest, response: HEALTH_REQUEST },
    { channel: IPC.variablesListEnvironments, response: [ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-1' },
      response: [ENV_REGION],
    },
    {
      channel: IPC.variablesList,
      args: { scope: 'collection', ownerId: 'col-1' },
      response: [COL_REGION],
    },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await openHttpMode(page);
  await collectionRow(page, 'col-1').locator('[data-testid="tree-twisty"]').click();
  await page.locator('[data-testid="collection-row"][data-id="item-1"]').dblclick();
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();

  await page.fill('[data-testid="http-url"]', 'https://api.example.com/{{region}}');
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  await page.click('[data-testid="api-environment-select"]');
  await page.click('[data-testid="api-environment-option-off"]');
  await expect(page.locator('[data-testid="api-environment-select"]')).toHaveAttribute(
    'data-value',
    'off',
  );
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sendCalls = control.log().filter((e) => e.channel === IPC.httpSend);
  expect(sendCalls).toHaveLength(2);
  expect(sendCalls[0].args).toMatchObject({ url: 'https://api.example.com/us-environment' });
  expect(sendCalls[1].args).toMatchObject({ url: 'https://api.example.com/us-collection' });
});

test('history lists prior values and offers no restore', async ({ relaunch }) => {
  const CURRENT = {
    id: 'var-1',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'baseUrl',
    value: 'v3',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
  };
  const HISTORY = [
    {
      id: 'h3',
      variableId: 'var-1',
      value: 'v3',
      isSecret: false,
      recordedAt: '2026-01-03T00:00:00.000Z',
    },
    {
      id: 'h2',
      variableId: 'var-1',
      value: 'v2',
      isSecret: false,
      recordedAt: '2026-01-02T00:00:00.000Z',
    },
    {
      id: 'h1',
      variableId: 'var-1',
      value: 'v1',
      isSecret: false,
      recordedAt: '2026-01-01T00:00:00.000Z',
    },
  ];

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: TREE },
    {
      channel: IPC.variablesList,
      args: { scope: 'collection', ownerId: 'col-1' },
      response: [CURRENT],
    },
    { channel: IPC.variablesHistory, args: { variableId: 'var-1' }, response: HISTORY },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await openVariablesDialog(page);
  await openVariableHistory(page, CURRENT.name);

  const entries = page.locator('[data-testid="variable-history-entry"]');
  await expect(entries).toHaveCount(3);
  await expect(entries.nth(0).locator('[data-testid="variable-history-value"]')).toHaveText('v3');
  await expect(entries.nth(1).locator('[data-testid="variable-history-value"]')).toHaveText('v2');
  await expect(entries.nth(2).locator('[data-testid="variable-history-value"]')).toHaveText('v1');

  await expect(page.locator('[data-testid="variable-history-restore"]')).toHaveCount(0);
});

// Backend half: apiflow.TestActiveEnvironmentResolvesBase stores the same fixture.
test("the active environment's base variable reaches the wire", async ({ relaunch }) => {
  const origins = { http: 'http://flow.test' };
  const envs = contract<{ id: string; isActive: boolean }[]>(
    'api-boot',
    'EnvironmentsService.List',
  );
  const vars = contract('api-boot', 'VariablesService.List', { origins });
  const sent = contract<{ url: string; environmentId: string }>(
    'api-boot',
    'args:HttpService.Send',
    {
      origins,
    },
  );
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.variablesListEnvironments, response: envs },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: envs[0].id },
      response: vars,
    },
    { channel: IPC.httpSend, response: sendAnswer('api-boot', { origins }) },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await openHttpMode(page);
  await page.click('[data-testid="new-request"]');
  await bindActiveEnvironment(page);
  await page.fill('[data-testid="http-url"]', '{{base}}/echo?from=ui');
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sendCalls = control.log().filter((e) => e.channel === IPC.httpSend);
  expect(sendCalls).toHaveLength(1);
  expect(sendCalls[0].args).toMatchObject({
    url: sent.url,
    environmentId: sent.environmentId,
  });
});

type Header = { name: string; value: string };

/** Opens HTTP mode, fills a new request with the URL and one header, and sends it. */
async function sendWithHeader(page: UiPage, url: string, header: Header): Promise<void> {
  await openHttpMode(page);
  await page.click('[data-testid="new-request"]');
  await bindActiveEnvironment(page);
  await page.fill('[data-testid="http-url"]', url);
  await page.click('[data-testid="http-request-pane-headers"]');
  const row = page.locator('[data-testid="http-header-row"]').first();
  await row.locator('[data-testid="http-header-name"]').fill(header.name);
  await row.locator('[data-testid="http-header-value"]').fill(header.value);
  await page.click('[data-testid="http-send"]');
}

/** Control for the api-http contracts' environment, which defines the secret `token`. */
function apiHttpEnvControl(): ControlSnapshot[] {
  const envs = contract<{ id: string }[]>('api-http', 'EnvironmentsService.List');
  return [
    { channel: IPC.variablesListEnvironments, response: envs },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: envs[0].id },
      response: contract('api-http', 'VariablesService.List'),
    },
  ];
}

// Backend half: httpflow.TestSendResolvesSecretsOnlyOnTheWire; the server gets plaintext, history
// keeps the placeholder.
test('a secret reference stays literal in the send args and the history list', async ({
  relaunch,
}) => {
  const origins = { http: 'http://flow.test' };
  const sent = contract<{ url: string; headers: unknown[]; environmentId: string }>(
    'api-http',
    'args:HttpService.Send',
    { origins },
  );
  const history = contract<{ url: string }[]>('api-http', 'ResponseHistoryService.List', {
    origins,
  });
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    ...apiHttpEnvControl(),
    { channel: IPC.httpSend, response: sendAnswer('api-http') },
    { channel: IPC.historyList, response: history },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await sendWithHeader(page, sent.url, sent.headers[0] as Header);
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sendCalls = control.log().filter((e) => e.channel === IPC.httpSend);
  expect(sendCalls).toHaveLength(1);
  expect(sendCalls[0].args).toMatchObject({
    url: sent.url,
    headers: sent.headers,
    environmentId: sent.environmentId,
  });

  await page.click('[data-testid="http-response-pane-history"]');
  const rows = page.locator('[data-testid="http-history-row"]');
  await expect(rows).toHaveCount(history.length);
  await expect(rows.first()).toContainText('200');
  await expect(rows.first()).not.toContainText('sekret');
});

// Backend half: httpflow.TestSendMasksEchoedSecretSpellings; a server echoing the secret in every
// spelling shows only the placeholder.
test('a server echoing the secret in every spelling shows only the placeholder', async ({
  relaunch,
}) => {
  const origins = { http: 'http://flow.test' };
  const sent = contract<{ url: string; headers: Header[] }>(
    'api-http-echo',
    'args:HttpService.Send',
    { origins },
  );
  const res = contract<{ status: number; headers: Header[] }>('api-http-echo', 'HttpService.Send', {
    origins,
  });
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    ...apiHttpEnvControl(),
    { channel: IPC.httpSend, response: res },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await sendWithHeader(page, sent.url, sent.headers[0]);
  await expect(page.locator('[data-testid="http-status"]')).toContainText('204');

  await page.click('[data-testid="http-response-pane-headers"]');
  const formRows = page
    .locator('[data-testid="response-header-row"]')
    .filter({ hasText: 'X-Form-' });
  await expect(formRows).toHaveCount(6);
  for (const r of await formRows.all()) await expect(r).toContainText('{{token}}');
  const headers = page.locator('[data-testid="http-response-headers"]');
  await expect(headers).not.toContainText('tok "q"');
  // base64 of the secret `tok "q"/x+y=z 99`
  await expect(headers).not.toContainText('dG9rICJxIi94K3k9eiA5OQ==');
});
