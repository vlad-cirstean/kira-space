// Saving a scratch request to a collection carries what it recorded over to the new item.

import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, apiTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { grpcTab, savedHttpRequest, UNARY_SCHEMA } from './support/apiMode';

const NOW = '2026-01-01T00:00:00.000Z';
const URL = 'https://api.example.com/orders';
const TREE = {
  collections: [
    {
      id: 'col-1',
      name: 'Orders',
      file: 'orders.collection.yaml',
      environment: '',
      sortOrder: 0,
      createdAt: NOW,
      updatedAt: NOW,
    },
  ],
  items: [],
};

function created(protocol: 'http' | 'grpc') {
  return {
    id: 'item-new',
    collectionId: 'col-1',
    parentId: null,
    kind: 'request',
    name: 'Orders',
    sortOrder: 0,
    method: protocol === 'http' ? 'GET' : '',
    url: protocol === 'http' ? URL : '',
    protocol,
    createdAt: NOW,
    updatedAt: NOW,
  };
}

test('saving a scratch HTTP request keeps its response history', async ({ relaunch }) => {
  const entry = {
    id: 'h1',
    itemId: null,
    tabId: 'tab-save-1',
    sentAt: NOW,
    method: 'GET',
    url: URL,
    environment: '',
    status: 200,
    statusText: 'OK',
    elapsedMs: 60,
    bodyBytes: 40,
    storedBytes: 110,
  };
  const control: ControlSnapshot[] = [
    {
      channel: IPC.tabsList,
      response: [
        {
          id: 'tab-save-1',
          connectionId: null,
          workspaceId: null,
          path: 'request',
          kind: 'http-request',
          order: 0,
          active: true,
          state: {
            ...savedHttpRequest(URL),
            itemId: null,
            name: '',
            requestPane: 'params',
            responsePane: 'history',
            responseView: 'pretty',
            requestPaneHeight: 0,
          },
        },
      ],
    },
    { channel: IPC.collectionsList, response: TREE },
    { channel: IPC.collectionsCreateItem, response: created('http') },
    { channel: IPC.collectionsGetRequest, response: savedHttpRequest(URL) },
    { channel: IPC.historyList, args: { itemId: '', tabId: 'tab-save-1' }, response: [entry] },
    { channel: IPC.historyAdopt, response: { adopted: 1 } },
    {
      channel: IPC.historyList,
      args: { itemId: 'item-new', tabId: 'tab-save-1' },
      response: [{ ...entry, itemId: 'item-new' }],
    },
  ];
  const { window: page, control: ipc } = await relaunch({ control });
  const rows = page.locator('[data-testid="http-history-row"]');
  await expect(rows).toHaveCount(1);

  await page.click('[data-testid="http-save"]');
  await page.click('[data-testid="save-request-submit"]');
  await expect(page.locator('[data-testid="save-request-dialog"]')).toHaveCount(0);

  await expect
    .poll(() =>
      ipc
        .log()
        .filter((e) => e.channel === IPC.historyAdopt)
        .map((e) => e.args),
    )
    .toEqual([{ tabId: 'tab-save-1', itemId: 'item-new' }]);
  await expect(rows).toHaveCount(1);
});

test('saving a scratch gRPC request keeps its call history', async ({ relaunch }) => {
  const entry = {
    id: 'call-1',
    itemId: null,
    tabId: 'tab-grpc-1',
    calledAt: NOW,
    target: 'demo.example.com:443',
    method: 'demo.Echo/SayHello',
    streaming: 'unary',
    environment: '',
    code: 0,
    codeName: 'OK',
    statusMessage: '',
    elapsedMs: 5,
    messageCount: 1,
    messageBytes: 20,
    storedBytes: 20,
  };
  const tab = grpcTab({ target: 'demo.example.com:443' });
  const control: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [tab] },
    { channel: IPC.collectionsList, response: TREE },
    { channel: IPC.grpcDescribe, response: UNARY_SCHEMA },
    { channel: IPC.collectionsCreateGrpcItem, response: created('grpc') },
    { channel: IPC.collectionsGetGrpcRequest, response: tab.state },
    { channel: IPC.grpcHistoryList, args: { itemId: '', tabId: 'tab-grpc-1' }, response: [entry] },
    { channel: IPC.grpcHistoryAdopt, response: { adopted: 1 } },
    {
      channel: IPC.grpcHistoryList,
      args: { itemId: 'item-new', tabId: 'tab-grpc-1' },
      response: [{ ...entry, itemId: 'item-new' }],
    },
  ];
  const { window: page, control: ipc } = await relaunch({ control });
  const rows = page.locator('[data-testid="grpc-history-row"]');
  await expect(rows).toHaveCount(1);

  await page.click('[data-testid="grpc-save"]');
  await page.click('[data-testid="save-request-submit"]');
  await expect(page.locator('[data-testid="save-request-dialog"]')).toHaveCount(0);

  await expect
    .poll(() =>
      ipc
        .log()
        .filter((e) => e.channel === IPC.grpcHistoryAdopt)
        .map((e) => e.args),
    )
    .toEqual([{ tabId: 'tab-grpc-1', itemId: 'item-new' }]);
  await expect(rows).toHaveCount(1);
});
