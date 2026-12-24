import type { ControlSnapshot, PortSnapshot } from '../../ipc/support/types';
import { apiTest, expect, part, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import { roundTrip } from '../support/moduleRoundTrip';
import { scrollTo, scrollTop } from '../support/scroll';
import { httpResponse, modeTab } from './support/apiMode';
import { connectAndExpand, connectionCreateArgs } from './support/connect';
import { newConnectionControl } from './support/connectionArgs';
import { container, openDocker, seedContainers, setupDocker } from './support/dockerFixture';
import { gridScroller } from './support/grid';
import {
  BIG_ROWS_PATH,
  bigRowsFixture,
  postgresConnectionSummary,
  WIDE_TABLE_PATH,
} from './support/postgresFixture';
import { findRow, treeContainer } from './support/tree';
import { wideTableDescribe, wideTableRead } from './support/wideTable';

// No backend half: the state is frontend-only and session-only, never sent over IPC.

/** Polls until two reads in a row agree, returns that value. */
async function settledLine(read: () => Promise<string | null | undefined>) {
  let previous: string | null | undefined;
  await expect
    .poll(
      async () => {
        const current = await read();
        const still = current !== undefined && current === previous;
        previous = current;
        return still;
      },
      { intervals: [300] },
    )
    .toBe(true);
  return previous;
}

const t = (id: string) => `[data-testid="${id}"]`;
const CONNECTION_ID = 'conn-module-state';
const FIXTURE = bigRowsFixture(CONNECTION_ID);

const STUDIO_CONTROL: ControlSnapshot[] = [
  ...newConnectionControl(
    connectionCreateArgs('State DB', 'green'),
    postgresConnectionSummary(CONNECTION_ID, 'State DB', 'green'),
  ),
  ...FIXTURE.control,
  wideTableDescribe(CONNECTION_ID),
];

const STUDIO_PORT: PortSnapshot[] = [...FIXTURE.port, wideTableRead(CONNECTION_ID)];

test('Studio: tree search and scroll and grid scroll survive a module round trip', async ({
  relaunch,
}) => {
  test.setTimeout(90_000);
  const { window: page } = await relaunch({ control: STUDIO_CONTROL, stream: STUDIO_PORT });
  await page.setViewportSize({ width: 1200, height: 420 });
  await connectAndExpand(page, 'State DB', 'green');

  await (await findRow(page, BIG_ROWS_PATH)).dblclick();
  await expect(gridScroller(page)).toBeVisible();
  const gridScrolled = await scrollTo(gridScroller(page), 400);
  await (await findRow(page, WIDE_TABLE_PATH)).dblclick();
  await page
    .locator(`${t('tab')}[data-tab-active="true"], ${t('tab')}`)
    .first()
    .click();
  await expect(gridScroller(page)).toBeVisible();
  await page.locator(t('tab')).nth(1).click();
  const treeScrolled = await scrollTo(treeContainer(page), 160);

  await roundTrip(page, 'api', 'studio');

  await expect.poll(() => scrollTop(treeContainer(page))).toBe(treeScrolled);
  await page.locator(t('tab')).first().click();
  await expect.poll(() => scrollTop(gridScroller(page))).toBe(gridScrolled);

  await page.locator(t('toggle-search')).click();
  await page.locator(t('tree-search')).fill('wide');
  await roundTrip(page, 'api', 'studio');
  await expect(page.locator(t('tree-search'))).toHaveValue('wide');
});

apiTest('API: response find and body scroll survive a module round trip', async ({ relaunch }) => {
  const body = JSON.stringify(
    Array.from({ length: 400 }, (_, i) => ({ id: i, name: `item-${i}` })),
    null,
    2,
  );
  const NOW = '2026-01-01T00:00:00.000Z';
  const tree = {
    collections: [
      {
        id: 'col-1',
        name: 'Bulk API',
        file: 'bulk-api.yaml',
        sortOrder: 0,
        createdAt: NOW,
        updatedAt: NOW,
        environment: '',
      },
    ],
    items: Array.from({ length: 40 }, (_, i) => ({
      id: `item-${i}`,
      collectionId: 'col-1',
      parentId: null,
      kind: 'request',
      name: `Request ${String(i).padStart(2, '0')}`,
      sortOrder: i,
      method: 'GET',
      url: `https://api.example.com/r/${i}`,
      createdAt: NOW,
      updatedAt: NOW,
      protocol: 'http',
    })),
  };
  const control: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: tree },
    {
      channel: IPC.httpSend,
      response: httpResponse({
        headers: [{ name: 'Content-Type', value: 'application/json' }],
        body,
        bodyBytes: body.length,
        elapsedMs: 12,
        finalUrl: 'https://api.example.com/items',
      }),
    },
  ];
  const { window: page } = await relaunch({ control });
  await page.setViewportSize({ width: 1200, height: 700 });
  await modeTab(page, 'api').click();
  await expect(page.locator(t('toggle-search'))).toBeVisible();
  await page.locator(t('toggle-search')).click();
  await page.locator(t('tree-search')).fill('Request');
  await page.locator(`${t('collection-row')}[data-id="col-1"] ${t('tree-twisty')}`).click();
  const apiTree = page.locator(`${t('tree-background')} ${part('tree-list')}`);
  const treeScrolled = await scrollTo(apiTree, 300);
  await page.click(t('new-request-start'));
  await page.fill(t('http-url'), 'https://api.example.com/items');
  await page.click(t('http-send'));
  await expect(page.locator(t('http-status'))).toContainText('200');

  await page.locator(t('http-find-toggle')).click();
  await page.locator(t('http-find-input')).fill('item-3');

  // Monaco scrolls by wheel; its first rendered line moves.
  const firstLine = async () => {
    const lines = await page
      .locator(`${t('http-request-view')} ${part('editor')} ${part('editor-line')}`)
      .all();
    const placed = await Promise.all(
      lines.map(async (l) => ({
        top: (await l.boundingBox())?.y ?? Number.POSITIVE_INFINITY,
        text: await l.textContent(),
      })),
    );
    return placed.sort((a, b) => a.top - b.top)[0]?.text;
  };
  // The find reveals its match asynchronously after typing: wait for the first line to hold still.
  const atTop = await settledLine(firstLine);
  await page
    .locator(`${t('http-request-view')} ${part('editor')}`)
    .last()
    .hover();
  await page.mouse.wheel(0, 2400);
  await expect.poll(firstLine).not.toBe(atTop);
  // The find bar re-reveals its match after the wheel settles: compare the settled position.
  const scrolled = await settledLine(firstLine);
  expect(scrolled).not.toBe(atTop);

  await roundTrip(page, 'studio', 'api');

  await expect(page.locator(t('tree-search'))).toHaveValue('Request');
  await expect
    .poll(() => scrollTop(page.locator(`${t('tree-background')} ${part('tree-list')}`)))
    .toBe(treeScrolled);
  await expect(page.locator(t('http-find-input'))).toHaveValue('item-3');
  await expect.poll(firstLine).toBe(scrolled);
});

test('Docker: panel search, list scroll and logs query survive a module round trip', async ({
  relaunch,
}) => {
  const { page, docker, state } = await setupDocker(relaunch);
  state.containers = [
    ...seedContainers(),
    ...Array.from({ length: 40 }, (_, i) =>
      container(`c-bulk-${i}`, `bulk-job-${String(i).padStart(2, '0')}`, 'running'),
    ),
  ];
  await page.setViewportSize({ width: 1200, height: 520 });
  await openDocker(page);

  await page.locator(t('docker-row')).first().click();
  await expect(page.locator(t('docker-container-detail'))).toBeVisible();
  await page.locator(t('docker-tab-logs')).click();
  await expect.poll(() => docker.calls('LogsOpen').length).toBe(1);
  await page.locator(t('docker-logs-filter')).fill('boom');
  await page.locator(t('toggle-search')).click();
  await page.locator(t('tree-search')).fill('o');

  const list = page.locator(`${t('docker-container-list')}`);
  const scrolled = await scrollTo(list, 300);

  await roundTrip(page, 'studio', 'docker');

  await expect(page.locator(t('tree-search'))).toHaveValue('o');
  await expect.poll(() => scrollTop(page.locator(t('docker-container-list')))).toBe(scrolled);
  await expect(page.locator(t('docker-logs-filter'))).toHaveValue('boom');
  await emitWailsEvent(page, 'kira:docker:logs', { streamId: 'none', lines: [], ended: false });
});
