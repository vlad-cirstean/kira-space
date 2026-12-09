import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import {
  httpResponse,
  openHttpMode,
  openHttpRequestView,
  savedHttpRequest,
} from './support/apiMode';
import { collectionRow } from './support/apiRows';

// Backend half: envflow.TestEnvironmentsResolve. Same scenario, same contract: a request reads the
// environment its collection's binding names (active follows the picker, off reads none, a stem
// pins one); a scratch request follows its own binding. Go answers Effective, so the mock replays
// its answers and the spec asserts the URL and header each send carries.

const origins = { http: 'http://flow.test' };
const NOW = '2026-01-01T00:00:00.000Z';
const STAGING_ID = '00000000-0000-4000-8000-000000000001';
const PROD_ID = '00000000-0000-4000-8000-000000000002';

interface Row {
  id: string;
  environment: string;
  name: string;
}
const tree = contract<{ collections: Row[]; items: unknown[] }>(
  'environments-resolve',
  'CollectionsService.List',
  { origins },
);
const effective = (key: string) =>
  contract('environments-resolve', `EnvironmentsService.Effective#${key}`, { origins });
const environmentList = (key: string) =>
  contract('environments-resolve', `EnvironmentsService.List#${key}`, { origins });
const collectionId = (name: string): string => {
  const row = tree.collections.find((c) => c.name === name);
  if (!row) throw new Error(`contract has no collection ${name}`);
  return row.id;
};
const ORDERS = collectionId('Orders');
const MISC = collectionId('Misc');
const PINNED = collectionId('Pinned');

const itemOf = (collection: string, id: string) => ({
  id,
  collectionId: collection,
  parentId: null,
  kind: 'request',
  name: `Request ${id}`,
  sortOrder: 0,
  method: 'GET',
  url: '{{base_url}}/x',
  createdAt: NOW,
  updatedAt: NOW,
});
const TREE = {
  collections: tree.collections,
  items: [itemOf(ORDERS, 'item-orders'), itemOf(MISC, 'item-misc'), itemOf(PINNED, 'item-pinned')],
};
const PLAIN = savedHttpRequest('{{base_url}}/x');
const WITH_TOKEN = savedHttpRequest('{{base_url}}/x', {
  headers: [{ name: 'Authorization', value: 'Bearer {{token}}', enabled: true }],
});

const effectiveFor = (key: string, collection: string, environment: string): ControlSnapshot => ({
  channel: IPC.environmentsEffective,
  args: { collectionId: collection, environmentId: environment },
  response: effective(key),
});

function control(
  active: 'none' | 'staging',
  extra: ControlSnapshot[],
  request: Record<string, unknown> = PLAIN,
): ControlSnapshot[] {
  return [
    { channel: IPC.collectionsList, response: TREE },
    { channel: IPC.variablesListEnvironments, response: environmentList(`${active}-active`) },
    { channel: IPC.collectionsGetRequest, response: request },
    { channel: IPC.httpSend, response: httpResponse() },
    ...extra,
  ];
}

async function openSaved(page: import('@playwright/test').Page, collection: string, item: string) {
  await collectionRow(page, collection).locator('[data-testid="tree-twisty"]').click();
  await page.locator(`[data-testid="collection-row"][data-id="${item}"]`).dblclick();
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();
}

test('with no environment active the collection default is sent and the status item says so', async ({
  relaunch,
}) => {
  const { window: page, control: log } = await relaunch({
    control: control('none', [effectiveFor('none-plain', ORDERS, '')]),
  });
  await openHttpMode(page);
  await openSaved(page, ORDERS, 'item-orders');

  await expect(page.locator('[data-testid="status-environment"]')).toContainText('No environment');
  await expect(page.locator('[data-testid="status-environment"]')).toHaveAttribute(
    'data-value',
    '',
  );
  await expect(page.locator('[data-testid="api-environment-select"]')).toContainText(
    'No environment',
  );
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sent = log.log().filter((e) => e.channel === IPC.httpSend);
  expect(sent).toHaveLength(1);
  expect(sent[0].args).toMatchObject({
    url: 'http://flow.test/default/x',
    collectionId: ORDERS,
    environmentId: '',
  });
});

test('an active environment overrides the collection default and the secret stays a reference', async ({
  relaunch,
}) => {
  const { window: page, control: log } = await relaunch({
    control: control('staging', [effectiveFor('staging', ORDERS, STAGING_ID)], WITH_TOKEN),
  });
  await openHttpMode(page);
  await openSaved(page, ORDERS, 'item-orders');

  await expect(page.locator('[data-testid="status-environment"]')).toContainText('Staging');
  await expect(page.locator('[data-testid="api-environment-select"]')).toContainText('Staging');
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sent = log.log().filter((e) => e.channel === IPC.httpSend);
  expect(sent).toHaveLength(1);
  expect(sent[0].args).toMatchObject({
    url: 'http://flow.test/staging/x',
    collectionId: ORDERS,
    environmentId: STAGING_ID,
    headers: [{ name: 'Authorization', value: 'Bearer {{token}}' }],
  });
  expect(JSON.stringify(sent[0].args)).not.toContain('s3cr3t');
});

test('an off collection ignores the active environment', async ({ relaunch }) => {
  const { window: page, control: log } = await relaunch({
    control: control('staging', [effectiveFor('off', MISC, STAGING_ID)]),
  });
  await openHttpMode(page);
  await openSaved(page, MISC, 'item-misc');

  await expect(page.locator('[data-testid="api-environment-select"]')).toContainText('Off');
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sent = log.log().filter((e) => e.channel === IPC.httpSend);
  expect(sent[0].args).toMatchObject({ url: 'http://flow.test/default/x', collectionId: MISC });
});

test('a collection pinned to an environment reads it whichever is active', async ({ relaunch }) => {
  const { window: page, control: log } = await relaunch({
    control: control('staging', [effectiveFor('pinned', PINNED, STAGING_ID)]),
  });
  await openHttpMode(page);
  await openSaved(page, PINNED, 'item-pinned');

  await expect(page.locator('[data-testid="api-environment-select"]')).toContainText('Staging');
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sent = log.log().filter((e) => e.channel === IPC.httpSend);
  expect(sent[0].args).toMatchObject({ url: 'http://flow.test/staging/x', collectionId: PINNED });
});

test('a scratch tab pinned to Prod sends Prod whichever is active', async ({ relaunch }) => {
  const { window: page, control: log } = await relaunch({
    control: control('staging', [effectiveFor('scratch', '', PROD_ID)]),
  });
  await openHttpRequestView(page);

  const picker = page.locator('[data-testid="api-environment-select"]');
  await expect(picker).toContainText('Off');
  await picker.click();
  await page.click('[data-testid="api-environment-option"][data-value="prod"]');
  await expect(picker).toContainText('Prod');

  await page.fill('[data-testid="http-url"]', '{{base_url}}/x');
  await page.click('[data-testid="http-send"]');
  await expect(page.locator('[data-testid="http-status"]')).toContainText('200');

  const sent = log.log().filter((e) => e.channel === IPC.httpSend);
  expect(sent[0].args).toMatchObject({
    url: 'http://flow.test/prod/x',
    collectionId: '',
    environmentId: PROD_ID,
  });
});
