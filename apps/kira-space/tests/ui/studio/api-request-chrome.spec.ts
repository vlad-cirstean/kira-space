// A request tab's menu, its Save button, its history rows and its body modes.

import type { ControlSnapshot } from '../../ipc/support/types';
import { expect, apiTest as test, type UiPage } from '../fixtures';
import { IPC } from '../support/ipcChannels';
import { savedHttpRequest } from './support/apiMode';

const URL = 'https://api.example.com/orders';

function requestTab(id: string, order: number, state: Record<string, unknown> = {}) {
  return {
    id,
    connectionId: null,
    workspaceId: null,
    path: 'request',
    kind: 'http-request',
    order,
    active: order === 0,
    state: {
      ...savedHttpRequest(URL),
      itemId: null,
      name: '',
      requestPane: 'params',
      responsePane: 'body',
      responseView: 'pretty',
      requestPaneHeight: 0,
      ...state,
    },
  };
}

function tabOf(page: UiPage, id: string) {
  return page.locator(`[data-testid="tab"][data-tab-id="${id}"]`);
}

test('the tab menu turns incognito on and off, for a tab not yet shown too', async ({
  relaunch,
}) => {
  const control: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [requestTab('tab-a', 0), requestTab('tab-b', 1)] },
  ];
  const { window: page, control: ipc } = await relaunch({ control });
  const saved = () =>
    ipc
      .log()
      .filter((e) => e.channel === IPC.tabsSave)
      .map((e) => (e.args as { tabs: { id: string }[] }).tabs.map((t) => t.id))
      .at(-1);
  const item = page.locator('[data-testid="menu-item-incognito"]');

  await tabOf(page, 'tab-b').click({ button: 'right' });
  await expect(item).toContainText('Incognito');
  await item.click();
  await expect.poll(saved).toEqual(['tab-a']);
  await tabOf(page, 'tab-b').click();
  await expect(page.locator('[data-testid="http-incognito-chip"]')).toBeVisible();

  await tabOf(page, 'tab-b').click({ button: 'right' });
  await expect(item).toContainText('Turn off incognito');
  await item.click();
  await expect(page.locator('[data-testid="http-incognito-chip"]')).toHaveCount(0);
  await expect.poll(saved).toEqual(['tab-a', 'tab-b']);
});

test('Save says where it saves and why it is off', async ({ relaunch }) => {
  const control: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [requestTab('tab-a', 0)] },
  ];
  const { window: page } = await relaunch({ control });
  const tooltip = page.locator('[data-slot="tooltip-content"]').first();
  const save = page.locator('[data-testid="http-save"]');

  await save.hover();
  await expect(tooltip).toContainText('Save request to a collection');

  await page.click('[data-testid="http-incognito-toggle"]');
  await expect(save).toBeDisabled();
  await page.locator('[data-testid="http-url"]').hover();
  await save.hover({ force: true });
  await expect(tooltip).toContainText('Saving is off in an incognito tab');
});

test('each body mode says what it sends', async ({ relaunch }) => {
  const control: ControlSnapshot[] = [
    { channel: IPC.tabsList, response: [requestTab('tab-a', 0, { requestPane: 'body' })] },
  ];
  const { window: page } = await relaunch({ control });
  const tooltip = page.locator('[data-slot="tooltip-content"]').first();

  await page.locator('[data-testid="http-body-mode-none"]').hover();
  await expect(tooltip).toContainText('No request body');
  await page.locator('[data-testid="http-body-mode-file"]').hover();
  await expect(tooltip).toContainText('One local file');
});
