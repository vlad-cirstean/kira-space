import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { bindActiveEnvironment, httpResponse, openHttpModeAndNewRequest } from './support/apiMode';
import { editorText } from './support/editorText';

// Go tests prove what Go masks; this file proves the UI adds no leak.

test('a piped secret is never resolved client-side — the literal reference reaches httpSend, and the mocked Go response comes back masked', async ({
  relaunch,
}) => {
  const ENV = {
    id: 'env-1',
    name: 'Prod',
    file: 'prod.environment.yaml',
    sortOrder: 0,
    isActive: true,
    description: '',
  };
  const TOKEN_VAR = {
    id: 'var-token',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'token',
    value: '',
    isSecret: true,
    sortOrder: 0,
    description: '',
  };
  const MASKED_REQUEST =
    'GET /v1 HTTP/1.1\r\nAuthorization: Bearer {{token | base64}}\r\nHost: api.example.com\r\n\r\n';
  const RESPONSE = httpResponse({
    wire: {
      request: MASKED_REQUEST,
      responseHead: 'HTTP/1.1 200 OK\r\n\r\n',
      fidelity: 'exact',
      maskedSecrets: 1,
      requestBodyElided: false,
    },
  });

  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.variablesListEnvironments, response: [ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-1' },
      response: [TOKEN_VAR],
    },
    { channel: IPC.httpSend, response: RESPONSE },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await openHttpModeAndNewRequest(page);
  await bindActiveEnvironment(page);
  await page.fill('[data-testid="http-url"]', 'https://api.example.com/v1');
  await page.click('[data-testid="http-request-pane-headers"]');
  const firstHeaderRow = page.locator('[data-testid="http-header-row"]').first();
  await firstHeaderRow.locator('[data-testid="http-header-name"]').fill('Authorization');
  await firstHeaderRow
    .locator('[data-testid="http-header-value"]')
    .fill('Bearer {{token | base64}}');

  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sendCalls = control.log().filter((e) => e.channel === IPC.httpSend);
  expect(sendCalls).toHaveLength(1);
  expect(sendCalls[0].args).toMatchObject({
    headers: [{ name: 'Authorization', value: 'Bearer {{token | base64}}' }],
  });

  // The mocked response stands in for Go's stage 2 result; Raw shows exactly that masked form.
  await page.click('[data-testid="http-response-pane-raw"]');
  const requestEditor = page.locator('[data-testid="http-wire-request-editor"]');
  const requestText = await editorText(requestEditor);
  expect(requestText).toContain('{{token | base64}}');
  expect(requestText).not.toContain('sk_live_');
});

test('the Raw pane and the persisted history entry both show the masked reference and never a value (D9)', async ({
  relaunch,
}) => {
  const MASKED_URL = 'https://api.example.com/v1?token=%7B%7Btoken%20%7C%20base64%7D%7D';
  const RESPONSE = httpResponse({
    finalUrl: MASKED_URL,
    wire: {
      request: `GET ${MASKED_URL} HTTP/1.1\r\nHost: api.example.com\r\n\r\n`,
      responseHead: 'HTTP/1.1 200 OK\r\n\r\n',
      fidelity: 'exact',
      maskedSecrets: 1,
      requestBodyElided: false,
    },
  });
  const HISTORY_ENTRY = {
    id: 'hist-1',
    itemId: null,
    tabId: 't1',
    sentAt: '2026-01-01T00:00:00.000Z',
    method: 'GET',
    url: MASKED_URL,
    environment: 'Prod',
    status: 200,
    statusText: 'OK',
    elapsedMs: 5,
    bodyBytes: 0,
    storedBytes: 0,
  };

  const ENV = {
    id: 'env-1',
    name: 'Prod',
    file: 'prod.environment.yaml',
    sortOrder: 0,
    isActive: true,
    description: '',
  };
  const TOKEN_VAR = {
    id: 'var-token',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'token',
    value: '',
    isSecret: true,
    sortOrder: 0,
    description: '',
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.variablesListEnvironments, response: [ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-1' },
      response: [TOKEN_VAR],
    },
    { channel: IPC.httpSend, response: RESPONSE },
    { channel: IPC.historyList, response: [HISTORY_ENTRY] },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await openHttpModeAndNewRequest(page);
  await bindActiveEnvironment(page);
  await page.fill(
    '[data-testid="http-url"]',
    'https://api.example.com/v1?token={{token | base64}}',
  );
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  await page.click('[data-testid="http-response-pane-raw"]');
  const requestText = await editorText(page.locator('[data-testid="http-wire-request-editor"]'));
  expect(requestText).toContain('%7B%7Btoken%20%7C%20base64%7D%7D');
  expect(requestText).not.toContain('sk_live_');

  await page.click('[data-testid="http-response-pane-history"]');
  const historyRow = page.locator('[data-testid="http-history-row"]').first();
  await expect(historyRow).toContainText('%7B%7Btoken%20%7C%20base64%7D%7D');
});

test('a request using both {{secret}} and {{secret | base64}} masks both forms, counted as one secret (D9(d))', async ({
  relaunch,
}) => {
  const MASKED_REQUEST =
    'GET /v1 HTTP/1.1\r\nX-Plain: {{token}}\r\nX-Piped: {{token | base64}}\r\nHost: api.example.com\r\n\r\n';
  const RESPONSE = httpResponse({
    wire: {
      request: MASKED_REQUEST,
      responseHead: 'HTTP/1.1 200 OK\r\n\r\n',
      fidelity: 'exact',
      maskedSecrets: 1,
      requestBodyElided: false,
    },
  });

  const CONTROL: ControlSnapshot[] = [{ channel: IPC.httpSend, response: RESPONSE }];
  const { window: page } = await relaunch({ control: CONTROL });

  await openHttpModeAndNewRequest(page);
  await bindActiveEnvironment(page);
  await page.fill('[data-testid="http-url"]', 'https://api.example.com/v1');
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  await page.click('[data-testid="http-response-pane-raw"]');
  const maskingNote = page.locator('[data-testid="http-wire-masking-note"]');
  await expect(maskingNote).toContainText('1 secret value is shown as');

  const requestText = await editorText(page.locator('[data-testid="http-wire-request-editor"]'));
  expect(requestText).toContain('{{token}}');
  expect(requestText).toContain('{{token | base64}}');
});
