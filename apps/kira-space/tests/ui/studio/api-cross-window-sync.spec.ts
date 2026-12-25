import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, studioTest as test } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { emitWailsEvent } from '../support/mockRuntime';
import {
  bindActiveEnvironment,
  modeTab,
  openHttpModeAndNewRequest,
  savedHttpRequest,
} from './support/apiMode';

const NOW = '2026-01-01T00:00:00.000Z';

test('an environments change adds an environment, and the selector lists it without a reload', async ({
  relaunch,
}) => {
  const ENV_STAGING = {
    id: 'env-1',
    name: 'Staging',
    file: 'staging.environment.yaml',
    sortOrder: 0,
    isActive: false,
    description: '',
    color: 'none',
  };
  const ENV_PRODUCTION = {
    id: 'env-2',
    name: 'Production',
    file: 'production.environment.yaml',
    sortOrder: 1,
    isActive: false,
    description: '',
    color: 'none',
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.variablesListEnvironments, response: [ENV_STAGING] },
    { channel: IPC.variablesListEnvironments, response: [ENV_STAGING, ENV_PRODUCTION] },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await openHttpModeAndNewRequest(page);

  const trigger = page.locator('[data-testid="api-environment-select"]');
  await trigger.click();
  await expect(page.locator('[data-testid="api-environment-menu"]')).toBeVisible();
  await expect(page.locator('[data-testid="api-environment-option"]')).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="api-environment-menu"]')).toHaveCount(0);

  await emitWailsEvent(page, IPC.apiDataChanged, { changes: [{ kind: 'environments' }] });

  await trigger.click();
  const options = page.locator('[data-testid="api-environment-option"]');
  await expect(options).toHaveCount(2);
  await expect(options.nth(1)).toContainText('Production');
});

test('a variables change for the active environment resolves the URL chip and Copy as cURL', async ({
  relaunch,
}) => {
  const ENV = {
    id: 'env-1',
    name: 'Prod',
    file: 'prod.environment.yaml',
    sortOrder: 0,
    isActive: true,
    description: '',
    color: 'none',
  };
  const HOST_VAR = {
    id: 'var-host',
    scope: 'environment',
    ownerId: 'env-1',
    name: 'host',
    value: 'api.example.com',
    isSecret: false,
    sortOrder: 0,
    description: '',
    secretSet: false,
  };
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: { collections: [], items: [] } },
    { channel: IPC.variablesListEnvironments, response: [ENV] },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-1' },
      response: [],
    },
    {
      channel: IPC.variablesList,
      args: { scope: 'environment', ownerId: 'env-1' },
      response: [HOST_VAR],
    },
    // Go answers what a send reads: nothing, then the host once the variable lands.
    {
      channel: IPC.environmentsEffective,
      args: { collectionId: '', environmentId: 'env-1' },
      response: [],
    },
    {
      channel: IPC.environmentsEffective,
      args: { collectionId: '', environmentId: 'env-1' },
      response: [
        {
          name: 'host',
          value: 'api.example.com',
          isSecret: false,
          secretSet: false,
          description: '',
          source: 'environment',
        },
      ],
    },
  ];
  const { window: page } = await relaunch({ control: CONTROL });

  await openHttpModeAndNewRequest(page);
  await bindActiveEnvironment(page);
  await page.fill('[data-testid="http-url"]', 'https://{{host}}/v1/x');

  const chip = page.locator('[data-testid="http-unresolved-chip"]');
  await expect(chip).toContainText('1 unresolved');

  await page.click('[data-testid="http-copy-as-curl"]');
  await expect(page.locator('[data-testid="copy-as-curl-dialog"]')).toBeVisible();
  await expect(page.locator('[data-testid="copy-as-curl-command"]')).toHaveValue(/\{\{host\}\}/);
  await page.click('[data-testid="copy-as-curl-dialog-close"]');
  await expect(page.locator('[data-testid="copy-as-curl-dialog"]')).toHaveCount(0);

  await emitWailsEvent(page, IPC.apiDataChanged, {
    changes: [{ kind: 'variables', scope: 'environment', ownerId: 'env-1' }],
  });

  await expect(chip).toHaveCount(0);
  await page.click('[data-testid="http-copy-as-curl"]');
  await expect(page.locator('[data-testid="copy-as-curl-command"]')).toHaveValue(
    /api\.example\.com/,
  );
});

test('a tree change removes an open request item, and Save falls back to Save as (D14 orphan)', async ({
  relaunch,
}) => {
  const TREE_WITH_ITEM = {
    collections: [
      {
        id: 'col-1',
        name: 'Orders API',
        sortOrder: 0,
        createdAt: NOW,
        updatedAt: NOW,
        file: '/home/test/api/collection.json',
        environment: '',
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
        protocol: 'http',
        createdAt: NOW,
        updatedAt: NOW,
      },
    ],
  };
  const TREE_ITEM_REMOVED = { collections: TREE_WITH_ITEM.collections, items: [] as unknown[] };
  const SAVED_REQUEST = savedHttpRequest('https://api.example.com/healthz');
  const CONTROL: ControlSnapshot[] = [
    { channel: IPC.collectionsList, response: TREE_WITH_ITEM },
    { channel: IPC.collectionsList, response: TREE_ITEM_REMOVED },
    { channel: IPC.collectionsGetRequest, response: SAVED_REQUEST },
  ];
  const { window: page, control } = await relaunch({ control: CONTROL });

  await modeTab(page, 'api').click();
  // A collection renders collapsed until opened: expand it before the item row is visible.
  const collectionRow = page.locator('[data-testid="collection-row"][data-id="col-1"]');
  await expect(collectionRow).toBeVisible();
  await collectionRow.locator('[data-testid="tree-twisty"]').click();
  const row = page.locator('[data-testid="collection-row"][data-id="item-1"]');
  await expect(row).toBeVisible();
  await row.dblclick();
  await expect(page.locator('[data-testid="http-request-view"]')).toBeVisible();
  await expect(page.locator('[data-testid="http-url"]')).toHaveValue(
    'https://api.example.com/healthz',
  );
  await expect(page.locator('[data-testid="http-dirty"]')).toHaveCount(0);
  await expect(page.locator('[data-testid="http-save"]')).toBeDisabled();

  await emitWailsEvent(page, IPC.apiDataChanged, { changes: [{ kind: 'tree' }] });
  await expect(row).toHaveCount(0);
  await expect(page.locator('[data-testid="http-save"]')).toBeEnabled();

  await page.click('[data-testid="http-save"]');
  await expect(page.locator('[data-testid="save-request-dialog"]')).toBeVisible();
  expect(control.log().filter((e) => e.channel === IPC.collectionsSaveRequest)).toHaveLength(0);
});
