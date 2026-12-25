import type { ControlSnapshot } from '../../ipc/support/types';
import { apiTest, expect, look, part, type UiPage } from '../../ui/fixtures';
import { withGrpcHistory } from '../../ui/studio/grpcHistory';
import {
  grpcTab,
  httpResponse,
  openHttpModeAndNewRequest,
  UNARY_SCHEMA,
} from '../../ui/studio/support/apiMode';
import { IPC } from '../../ui/support/ipcChannels';

// The gRPC request, the HTTP response panes and the response diff, for the look compare only: no
// committed picture covers them.

const test = apiTest.extend({
  relaunch: async ({ relaunch }, use) =>
    use((options) => relaunch({ ...options, control: withGrpcHistory(options?.control) })),
});

const UNARY_RESULT = {
  code: 0,
  codeName: 'OK',
  statusMessage: '',
  elapsedMs: 12,
  header: [{ name: 'content-type', value: 'application/grpc' }],
  trailer: [{ name: 'grpc-status', value: '0' }],
  messageCount: 1,
  messageBytes: 26,
  messages: [{ seq: 0, json: '{"message":"Hello, Ada!"}', wireBytes: 26, offsetMs: 0 }],
};

const GRPC_CONTROL: ControlSnapshot[] = [
  {
    channel: IPC.tabsList,
    response: [
      grpcTab(
        {
          target: 'demo.example.com:443',
          service: 'demo.Echo',
          method: 'SayHello',
          message: '{"name":"Ada"}',
        },
        { responsePane: 'messages' },
      ),
    ],
  },
  { channel: IPC.grpcDescribe, response: UNARY_SCHEMA },
  { channel: IPC.grpcCall, response: UNARY_RESULT },
];

async function openGrpcResult(page: UiPage): Promise<void> {
  await page.click('[data-testid="grpc-call"]');
  await expect(page.locator('[data-testid="grpc-status-chip"]')).toContainText('OK (0)');
  await expect(page.locator('[data-testid="grpc-message-entry"]')).toHaveCount(1);
}

test('gRPC request with a unary response', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: GRPC_CONTROL });
  await openGrpcResult(page);
  await look(page.locator('[data-testid="grpc-request-view"]'), 'grpc-request-view.png', {
    picture: false,
  });
});

test('gRPC response metadata', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: GRPC_CONTROL });
  await openGrpcResult(page);
  await page.click('[data-testid="grpc-response-pane-metadata"]');
  await expect(page.locator('[data-testid="grpc-response-metadata"]')).toContainText('grpc-status');
  await look(page.locator('[data-testid="grpc-request-view"]'), 'grpc-response-metadata.png', {
    picture: false,
  });
});

const EMPTY_REQUEST = {
  method: 'GET',
  url: 'https://api.example.com/orders/1',
  headers: [],
  body: {
    mode: 'none',
    raw: '',
    code: '',
    codeLanguage: '',
    urlEncoded: [],
    formData: [],
    file: '',
  },
};

const entry = (id: string, sentAt: string, status: number, statusText: string) => ({
  id,
  itemId: null,
  tabId: 't1',
  sentAt,
  method: 'GET',
  url: EMPTY_REQUEST.url,
  environment: '',
  status,
  statusText,
  elapsedMs: 50,
  bodyBytes: 36,
  storedBytes: 140,
});
const ENTRY_A = entry('cmp-a', '2024-06-01T08:00:00.000Z', 200, 'OK');
const ENTRY_B = entry('cmp-b', '2024-06-01T08:05:00.000Z', 404, 'Not Found');

const snapshot = (of: typeof ENTRY_A, headers: [string, string][], body: string) => ({
  entry: of,
  request: EMPTY_REQUEST,
  response: httpResponse({
    status: of.status,
    statusText: of.statusText,
    headers: headers.map(([name, value]) => ({ name, value })),
    body,
    bodyBytes: 36,
    elapsedMs: 50,
    finalUrl: EMPTY_REQUEST.url,
  }),
  bodyStored: true,
  bodyStorageTruncated: false,
  requestBodyStorageTruncated: false,
});

const HTTP_CONTROL: ControlSnapshot[] = [
  { channel: IPC.historyList, response: [ENTRY_B, ENTRY_A] },
  {
    channel: IPC.historyGet,
    args: { id: 'cmp-a' },
    response: snapshot(
      ENTRY_A,
      [
        ['Content-Type', 'application/json'],
        ['X-Total', '10'],
      ],
      '{"id":1,"name":"Ada"}',
    ),
  },
  {
    channel: IPC.historyGet,
    args: { id: 'cmp-b' },
    response: snapshot(
      ENTRY_B,
      [
        ['Content-Type', 'application/json'],
        ['X-Total', '12'],
        ['X-New', 'yes'],
      ],
      '{"id":1,"name":"Ada","active":true}',
    ),
  },
];

async function openHistory(page: UiPage): Promise<void> {
  await openHttpModeAndNewRequest(page);
  await page.click('[data-testid="http-response-pane-history"]');
  await expect(page.locator('[data-testid="http-history-row"]')).toHaveCount(2);
}

test('HTTP history list', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: HTTP_CONTROL });
  await openHistory(page);
  await look(page.locator('[data-testid="http-response-pane"]'), 'http-response-history.png', {
    picture: false,
  });
});

test('HTTP response headers of a stored entry', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: HTTP_CONTROL });
  await openHistory(page);
  await page.locator('[data-testid="http-history-row"]').nth(0).click();
  await page.click('[data-testid="http-response-pane-headers"]');
  await expect(page.locator('[data-testid="http-response-pane"]')).toContainText('X-New');
  await look(page.locator('[data-testid="http-response-pane"]'), 'http-response-headers.png', {
    picture: false,
  });
});

test('HTTP response diff', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: HTTP_CONTROL });
  await openHistory(page);
  const rows = page.locator('[data-testid="http-history-row"]');
  await rows.nth(0).locator('[data-testid="http-history-checkbox"]').check();
  await rows.nth(1).locator('[data-testid="http-history-checkbox"]').check();
  await page.click('[data-testid="http-history-compare"]');
  const dialog = page.locator('[data-testid="http-diff-dialog"]');
  await expect(dialog.locator('[data-testid="http-diff-header-row"]')).toHaveCount(2);
  await expect(dialog.locator(part('diff-editor'))).toBeVisible({ timeout: 10_000 });
  await look(dialog, 'http-response-diff.png', { picture: false });
});
