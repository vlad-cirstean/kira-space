import type { ConnectionSummary } from '@shared/domain/connection';
import type { ConnectionConfigView, ConnectionFileDetail } from '@shared/domain/connectionConfig';
import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, settle, studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { openHttpMode, savedHttpRequest } from './support/apiMode';
import { openVariableHistory, openVariablesTab } from './support/apiRows';
import { connectionRow } from './support/tree';

// An answer that lands after its view moved on shows nothing, and two secrets ask one after another.

const NOW = '2026-01-01T00:00:00.000Z';

const TREE = {
  collections: [
    {
      id: 'col-1',
      name: 'Orders API',
      file: 'orders-api.yaml',
      sortOrder: 0,
      createdAt: NOW,
      updatedAt: NOW,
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
      createdAt: NOW,
      updatedAt: NOW,
      protocol: 'http',
    },
  ],
};

const variable = (name: string, isSecret: boolean, sortOrder: number) => ({
  id: `var-${name}`,
  scope: 'collection',
  ownerId: 'col-1',
  name,
  value: '',
  isSecret,
  secretSet: isSecret,
  sortOrder,
  description: '',
});

test('a history reveal answered after the popover closed stays masked @desktop', async ({
  relaunch,
}) => {
  const entry = {
    id: 'hist-1',
    variableId: 'var-alpha',
    value: '',
    isSecret: true,
    recordedAt: NOW,
  };
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.collectionsList, response: TREE },
      {
        channel: IPC.variablesList,
        args: { scope: 'collection', ownerId: 'col-1' },
        response: [variable('alpha', false, 0)],
      },
      { channel: IPC.variablesHistory, args: { variableId: 'var-alpha' }, response: [entry] },
      {
        channel: IPC.variablesRevealHistory,
        args: { historyId: 'hist-1', confirmed: false },
        response: { value: 'late-old-word', error: null, outcome: 'revealed' },
        hold: true,
      },
    ],
  });
  const masked = page.locator('[data-testid="variable-history-masked"]');

  await openHttpMode(page);
  await openVariablesTab(page);
  await openVariableHistory(page, 'alpha');
  await page.click('[data-testid="variable-history-reveal"]');
  await page.keyboard.press('Escape');
  await expect(page.locator('[data-testid="variable-history-entry"]')).toHaveCount(0);
  await openVariableHistory(page, 'alpha');
  await expect(masked).toBeVisible();

  control.release(IPC.variablesRevealHistory);
  await settle(page, 'a kept late answer would have shown by now', 500);
  await expect(masked).toBeVisible();
  await expect(page.getByText('late-old-word')).toHaveCount(0);
});

test('Copy as curl asks for its secrets one after another', async ({ relaunch }) => {
  const names = ['first', 'second'];
  const reveals: ControlSnapshot[] = names.flatMap((name) => [
    {
      channel: IPC.variablesReveal,
      args: { variableId: `var-${name}`, confirmed: false },
      response: { value: null, error: null, outcome: 'confirmation-required' },
    },
    {
      channel: IPC.variablesReveal,
      args: { variableId: `var-${name}`, confirmed: true },
      response: { value: `${name}-word`, error: null, outcome: 'revealed' },
    },
  ]);
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.collectionsList, response: TREE },
      {
        channel: IPC.collectionsGetRequest,
        response: savedHttpRequest('https://api.example.com/{{first}}/{{second}}'),
      },
      { channel: IPC.variablesListEnvironments, response: [] },
      {
        channel: IPC.variablesList,
        args: { scope: 'collection', ownerId: 'col-1' },
        response: names.map((name, i) => variable(name, true, i)),
      },
      ...reveals,
    ],
  });
  const calls = () => control.log().filter((e) => e.channel === IPC.variablesReveal);
  const question = page.locator('[data-testid="confirm-dialog-message"]');
  const command = page.locator('[data-testid="copy-as-curl-command"]');

  await openHttpMode(page);
  await page
    .locator('[data-testid="collection-row"][data-id="col-1"] [data-testid="tree-twisty"]')
    .click();
  await page.locator('[data-testid="collection-row"][data-id="item-1"]').dblclick();
  await page.click('[data-testid="http-copy-as-curl"]');
  await page.click('[data-testid="copy-as-curl-reveal"]');

  // The next question opens as the one before closes, so the dialog is never gone between them.
  const yes = page.locator('[data-testid="confirm-dialog-confirm"]');
  await expect(question).toBeVisible();
  await expect.poll(() => calls().length).toBe(1);
  await yes.click();
  await expect.poll(() => calls().length).toBe(3);
  await expect(question).toBeVisible();
  await yes.click();

  await expect(command).toHaveValue(/first-word\/second-word/);
});

const list = () => contract<ConnectionSummary[]>('connection-files', 'ConnectionsService.List');

test('a password reveal answered after its field went shows nothing', async ({ relaunch }) => {
  const id = list()[0]?.id ?? '';
  const form = contract<object>('connection-form', 'form#read');
  const { window: page, control } = await relaunch({
    control: [
      { channel: IPC.connectionsList, response: list() },
      {
        channel: IPC.connectionConfigView,
        response: contract<ConnectionConfigView>(
          'connection-files',
          'ConnectionConfigService.View',
        ),
      },
      {
        channel: IPC.connectionConfigFile,
        response: {
          ...contract<ConnectionFileDetail>('connection-form', 'file#read'),
          file: 'local.yaml',
          id,
        },
      },
      { channel: IPC.connectionConfigForm, response: form },
      {
        channel: IPC.connectionsReveal,
        args: { id, confirmed: false },
        response: { password: 'late-pass-word', uri: null, error: null, outcome: 'revealed' },
        hold: true,
      },
    ],
  });
  await (await connectionRow(page, 'Local')).click({ button: 'right' });
  await page.click('[data-testid="menu-item-edit"]');
  await expect(page.locator('[data-testid="connection-name"]')).toHaveValue('Pg');
  const input = page.locator('[data-testid="connection-password"]');

  await page.click('[data-testid="connection-password-reveal"]');
  await page.click('[data-testid="connection-tab-advanced"]');
  await expect(input).toHaveCount(0);
  control.release(IPC.connectionsReveal);
  await settle(page, 'a kept late answer would have filled the field by now', 500);
  await page.click('[data-testid="connection-tab-general"]');

  await expect(input).toHaveValue('');
  await expect(input).toHaveAttribute('type', 'password');
});
