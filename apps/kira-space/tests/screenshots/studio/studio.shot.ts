import type { Page } from '@playwright/test';
import { DATA_OP } from '@shared/protocol/dataOps';
import { CAPTURE_LAUNCH } from '@workbench/testing/screenshots/capture';
import { part } from '@workbench/testing/ui/driver/parts';
import { blurFocused } from '@workbench/testing/ui/driver/web';
import type { ControlSnapshot, LogicalPage, PortSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../../ui/fixtures';
import { openHttpModeAndNewRequest } from '../../ui/studio/support/apiMode';
import {
  container,
  openContainer,
  openDocker,
  setupDocker,
} from '../../ui/studio/support/dockerFixture';
import { typeInto } from '../../ui/studio/support/editor';
import {
  connectionSummary,
  orderItemsPage,
  readPayload,
} from '../../ui/studio/support/engineFixture';
import { gridCell, gutterCell, sortIndicators } from '../../ui/studio/support/grid';
import { connectionRow, expandRow, findRow, openRowMenu } from '../../ui/studio/support/tree';
import { IPC } from '../../ui/support/ipcChannels';
import { emitWailsEvent } from '../../ui/support/mockRuntime';
import { shoot } from '../support/shoot';
import {
  ACME,
  CONNECTION_ID,
  col,
  DB_PATH,
  ORDER_COLUMNS,
  ORDER_ROWS,
  ORDERS_PATH,
  SCHEMA_PATH,
  SUMMARY,
} from './support/acme';

// Presentation screenshots of Studio from the production bundle against the mocked runtime; `bun
// run screenshots`.

const CONTROL: ControlSnapshot[] = [
  { channel: IPC.connectionsList, response: [SUMMARY] },
  { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/repos', files: [] } },
  { channel: IPC.adeTaskRepos, response: { repos: [], folders: [] } },
  { channel: IPC.adeTaskSessions, response: { sessions: [] } },
  ...ACME.control,
];

async function connectAndExpand(page: Page): Promise<void> {
  const row = connectionRow(page);
  await expect(row).toBeVisible();
  await openRowMenu(page, '');
  await page.click('[data-testid="menu-item-connect"]');
  await expect(row.locator(part('status-dot'))).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await expandRow(page, '');
  await expandRow(page, DB_PATH);
  await expandRow(page, SCHEMA_PATH);
}

// Every fixture order totals over 20, and the rows are written in `created_at` order.
const WHERE = 'total > 20';
const ORDER_BY = 'created_at ASC';
const FILTERED_ORDERS: PortSnapshot = {
  op: DATA_OP.read,
  payload: {
    ...readPayload(CONNECTION_ID, ORDERS_PATH, WHERE),
    sort: { kind: 'text', text: ORDER_BY },
  },
  response: {
    kind: 'read',
    page: orderItemsPage(ORDER_COLUMNS, ORDER_ROWS, 100),
    source: 'server',
  },
};

test('studio data grid', async ({ relaunch, consoleErrors }) => {
  const { window: page } = await relaunch({
    ...CAPTURE_LAUNCH,
    // Off UTC, so the cell editor's local and UTC readings differ.
    timezoneId: 'Europe/Berlin',
    control: CONTROL,
    stream: [...ACME.port, FILTERED_ORDERS],
  });
  await connectAndExpand(page);
  await (await findRow(page, ORDERS_PATH)).dblclick();

  const grid = page.locator('[data-testid="data-grid"]');
  await expect(grid).toBeVisible();
  const rows = page.locator('[data-testid="grid-row"]');
  await expect(rows.first()).toBeVisible({ timeout: 15_000 });
  await expect(grid).toContainText('Alice Morgan');
  // Typed and applied, so the toolbar shows a query the rows agree with.
  await page.fill('[data-testid="filter-orderby-input"]', ORDER_BY);
  await page.fill('[data-testid="filter-where-input"]', WHERE);
  await page.press('[data-testid="filter-where-input"]', 'Enter');
  await expect(sortIndicators(page)).toHaveCount(1);
  // A timestamp cell, so the cell editor shows its date readings and picker.
  await gridCell(page, 2, 'created_at').click();
  await expect(page.locator('[data-testid="cell-editor-panel"]')).toBeVisible();

  await shoot(page, 'studio-data-grid', consoleErrors);

  await gutterCell(page, 4).click({ button: 'right' });
  await expect(page.locator('[data-testid="context-menu"]')).toBeVisible();
  await shoot(page, 'studio-grid-row-menu', consoleErrors);
});

const QUERY = [
  'select c.name as customer, count(*) as orders, sum(o.total) as revenue',
  'from orders o',
  'join customers c on c.id = o.customer_id',
  "where o.status in ('paid', 'shipped', 'delivered')",
  'group by c.name',
  'order by revenue desc;',
].join('\n');

const RESULT_PAGE: LogicalPage = {
  kind: 'tabular',
  columns: [
    col('customer', 'text', 'text'),
    col('orders', 'bigint', 'number'),
    col('revenue', 'numeric', 'number'),
  ],
  rows: [
    ['Alice Morgan', '14', '2318.50'],
    ['Ben Carter', '11', '1904.25'],
    ['Chloe Hughes', '9', '1650.00'],
    ['Daniel Brooks', '8', '1388.75'],
    ['Emma Wright', '6', '972.40'],
    ['Oliver Grant', '5', '815.10'],
  ],
  position: {
    offset: 0,
    pageSize: 6,
    hasMore: false,
    nextToken: null,
    prevToken: null,
    strategy: 'offset',
  },
  truncatedCells: 0,
};

test('studio sql console', async ({ relaunch, consoleErrors }) => {
  const execute: PortSnapshot = {
    op: DATA_OP.execute,
    payload: {
      connectionId: CONNECTION_ID,
      path: ORDERS_PATH,
      statements: [QUERY.replace(/;$/, '')],
    },
    response: { kind: 'execute', pages: [RESULT_PAGE] },
  };
  const { window: page } = await relaunch({
    ...CAPTURE_LAUNCH,
    control: CONTROL,
    stream: [...ACME.port, execute],
  });
  await connectAndExpand(page);
  await openRowMenu(page, ORDERS_PATH);
  await page.click('[data-testid="menu-item-open-console"]');

  const view = page.locator('[data-testid="console-view"]');
  await expect(view).toBeVisible();
  await typeInto(view, page, QUERY, { paste: true });
  await expect(view.locator(part('editor-lines'))).toContainText('order by revenue desc');
  await page.click('[data-testid="console-run-all"]');
  await expect(view.locator('[data-testid="console-result-grid"]')).toContainText('Alice Morgan');

  // Monaco's caret blink is JS-driven: blur the editor so two runs match.
  await blurFocused(page);
  await expect(view.locator(part('editor')).first()).not.toBeFocused();

  await shoot(page, 'studio-sql-console', consoleErrors);
});

const API_STAMP = '2026-09-20T09:00:00Z';
const apiCollection = (id: string, name: string, order: number) => ({
  id,
  name,
  file: `${name.toLowerCase().replace(/ /g, '-')}.collection.yaml`,
  sortOrder: order,
  environment: '',
  createdAt: API_STAMP,
  updatedAt: API_STAMP,
});
const apiItem = (
  collectionId: string,
  id: string,
  kind: 'request' | 'folder',
  name: string,
  method: string,
  url: string,
  order: number,
  parentId: string | null = null,
) => ({
  collectionId,
  id,
  kind,
  name,
  method,
  url,
  parentId,
  protocol: 'http',
  sortOrder: order,
  createdAt: API_STAMP,
  updatedAt: API_STAMP,
});
const API_TREE = {
  collections: [
    apiCollection('col-orders', 'Orders API', 0),
    apiCollection('col-customers', 'Customers API', 1),
    apiCollection('col-billing', 'Billing', 2),
  ],
  items: [
    apiItem('col-orders', 'o-list', 'request', 'List orders', 'GET', '/v1/orders', 0),
    apiItem('col-orders', 'o-get', 'request', 'Get order', 'GET', '/v1/orders/4217', 1),
    apiItem('col-orders', 'o-create', 'request', 'Create order', 'POST', '/v1/orders', 2),
    apiItem('col-orders', 'o-cancel', 'request', 'Cancel order', 'DELETE', '/v1/orders/4217', 3),
    apiItem('col-customers', 'c-list', 'request', 'List customers', 'GET', '/v1/customers', 0),
    apiItem('col-customers', 'c-get', 'request', 'Get customer', 'GET', '/v1/customers/88', 1),
    apiItem(
      'col-customers',
      'c-update',
      'request',
      'Update customer',
      'PUT',
      '/v1/customers/88',
      2,
    ),
    apiItem('col-billing', 'b-invoices', 'request', 'List invoices', 'GET', '/v1/invoices', 0),
    apiItem('col-billing', 'b-refund', 'request', 'Refund payment', 'POST', '/v1/refunds', 1),
  ],
};

test('studio api request', async ({ relaunch, consoleErrors }) => {
  const body = JSON.stringify(
    {
      id: 4217,
      customer: 'Alice Morgan',
      status: 'shipped',
      items: [
        { sku: 'KB-104', qty: 1, price: 89.9 },
        { sku: 'MS-220', qty: 2, price: 24.5 },
      ],
      total: 138.9,
    },
    null,
    2,
  );
  const response = {
    status: 200,
    statusText: 'OK',
    proto: 'HTTP/1.1',
    headers: [
      { name: 'content-type', value: 'application/json; charset=utf-8' },
      { name: 'cache-control', value: 'no-cache' },
      { name: 'x-request-id', value: '9f3c2a71' },
    ],
    body,
    bodyEncoding: 'utf8',
    bodyBytes: body.length,
    bodyTruncated: false,
    elapsedMs: 84,
    finalUrl: 'https://api.acme.example/v1/orders/4217?status=shipped&expand=items&limit=25',
    redirects: [],
  };
  const { window: page } = await relaunch({
    ...CAPTURE_LAUNCH,
    control: [
      { channel: IPC.collectionsList, response: API_TREE },
      { channel: IPC.apiConfigView, response: { files: [], secrets: [] } },
      { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/repos', files: [] } },
      { channel: IPC.adeTaskRepos, response: { repos: [], folders: [] } },
      { channel: IPC.adeTaskSessions, response: { sessions: [] } },
      { channel: IPC.httpSend, response },
    ],
  });
  await openHttpModeAndNewRequest(page);
  for (const id of ['col-orders', 'col-customers']) {
    await page
      .locator(`[data-testid="collection-row"][data-id="${id}"] [data-testid="tree-twisty"]`)
      .click();
  }
  await expect(page.getByText('Get customer')).toBeVisible();
  await page.fill(
    '[data-testid="http-url"]',
    'https://api.acme.example/v1/orders/4217?status=shipped&expand=items&limit=25',
  );
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toHaveText('200 OK');
  await expect(page.locator('[data-testid="http-request-view"]')).toContainText('Alice Morgan');
  await shoot(page, 'studio-api', consoleErrors);
});

const ENGINE_CONNECTIONS = [
  SUMMARY,
  connectionSummary(
    'mariadb',
    3306,
    'orders_replica',
    'reader',
    'conn-orders',
    'Orders replica',
    'teal',
  ),
  connectionSummary('mysql', 3306, 'crm', 'crm_app', 'conn-crm', 'Legacy CRM', 'orange'),
  connectionSummary(
    'sqlite',
    0,
    'analytics.db',
    '',
    'conn-analytics',
    'Analytics scratch',
    'violet',
  ),
  connectionSummary('clickhouse', 8123, 'events', 'default', 'conn-events', 'Clickstream', 'amber'),
  connectionSummary(
    'mongodb',
    27017,
    'catalog',
    'catalog_app',
    'conn-catalog',
    'Product catalog',
    'green',
  ),
  connectionSummary('redis', 6379, '0', '', 'conn-cache', 'Session cache', 'red'),
  connectionSummary('kafka', 9092, '', '', 'conn-stream', 'Order events', 'indigo'),
  connectionSummary('sqs', 443, '', '', 'conn-queue', 'Fulfilment queue', 'magenta'),
  connectionSummary('s3', 443, 'acme-exports', '', 'conn-bucket', 'Export bucket', 'blue'),
].map((c, i) => ({ ...c, sortOrder: i }));

test('studio connections', async ({ relaunch, consoleErrors }) => {
  const { window: page } = await relaunch({
    ...CAPTURE_LAUNCH,
    control: [
      { channel: IPC.connectionsList, response: ENGINE_CONNECTIONS },
      { channel: IPC.repoConfigList, response: { dir: '~/.kira-space/repos', files: [] } },
      { channel: IPC.adeTaskRepos, response: { repos: [], folders: [] } },
      { channel: IPC.adeTaskSessions, response: { sessions: [] } },
      ...ACME.control,
    ],
    stream: ACME.port,
  });
  const row = connectionRow(page, 'Acme shop');
  await expect(row).toBeVisible();
  await row.click({ button: 'right' });
  await page.click('[data-testid="menu-item-connect"]');
  await expect(row.locator(part('status-dot'))).toHaveAttribute('data-status', 'connected', {
    timeout: 10_000,
  });
  await row.locator('[data-testid="tree-twisty"]').click();
  await expandRow(page, DB_PATH);
  await expandRow(page, SCHEMA_PATH);
  await expect(connectionRow(page)).toHaveCount(ENGINE_CONNECTIONS.length);

  await shoot(page, 'studio-connections', consoleErrors);
});

const DOCKER_CONTAINERS = [
  container('c-web', 'shop-web-1', 'running', {
    image: 'acme/shop-web:1.4.0',
    status: 'Up 3 hours',
    ports: [{ ip: '0.0.0.0', privatePort: 3000, publicPort: 3000, type: 'tcp' }],
    composeProject: 'shop',
    composeService: 'web',
    origin: 'compose',
    originName: 'shop',
  }),
  container('c-db', 'shop-db-1', 'running', {
    image: 'postgres:16',
    status: 'Up 3 hours',
    ports: [{ ip: '0.0.0.0', privatePort: 5432, publicPort: 5432, type: 'tcp' }],
    composeProject: 'shop',
    composeService: 'db',
    origin: 'compose',
    originName: 'shop',
  }),
  container('c-cache', 'shop-cache-1', 'running', {
    image: 'redis:7',
    status: 'Up 3 hours',
    composeProject: 'shop',
    composeService: 'cache',
    origin: 'compose',
    originName: 'shop',
  }),
  container('c-mail', 'mailpit', 'running', {
    image: 'axllent/mailpit:latest',
    status: 'Up 2 days',
  }),
  container('c-old', 'seed-job', 'exited', { image: 'acme/shop-web:1.4.0' }),
];

test('studio docker', async ({ relaunch, consoleErrors }) => {
  const { page, docker, state } = await setupDocker(relaunch, { launch: CAPTURE_LAUNCH });
  state.containers.splice(0, state.containers.length, ...DOCKER_CONTAINERS);
  await openDocker(page);
  await openContainer(page, 'shop-web-1', 'logs');
  await expect.poll(() => docker.calls('LogsOpen').length).toBe(1);
  const { streamId } = docker.calls('LogsOpen')[0].args as { streamId: string };
  await emitWailsEvent(page, 'kira:docker:logs', {
    streamId,
    lines: [
      { stream: 'stdout', text: 'ready on http://0.0.0.0:3000' },
      { stream: 'stdout', text: 'GET /api/orders 200 12ms' },
      { stream: 'stdout', text: 'GET /api/orders/4217 200 9ms' },
      { stream: 'stderr', text: 'warn: slow query on orders (240ms)' },
      { stream: 'stdout', text: 'POST /api/orders 201 31ms' },
      { stream: 'stdout', text: 'GET /api/customers 200 14ms' },
    ],
    ended: false,
  });
  await expect(page.locator('[data-testid="docker-log-line"]')).toHaveCount(6);

  await shoot(page, 'studio-docker', consoleErrors);
});
