import type { UiLocator, UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import type { ControlSnapshot } from '../../ipc/support/types';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { modeTab } from './support/apiMode';
import {
  container,
  type Json,
  NO_RESOURCES,
  openDocker,
  setupDocker,
} from './support/dockerFixture';
import { customScript } from './support/scriptFixture';

const OLD_ID = 'c-wording-0001';

async function dockerPage(
  relaunch: Parameters<typeof setupDocker>[0],
  containers: ReturnType<typeof container>[],
) {
  const { page } = await setupDocker(relaunch, {
    containers,
    detail: {},
    handlers: {
      ...NO_RESOURCES,
      ContainerEditSpec: () => ({
        ...contract<Json>('docker-edit', 'DockerService.ContainerEditSpec'),
        id: OLD_ID,
        baseHash: 'hash-1',
      }),
    },
  });
  await openDocker(page);
  return page;
}

const tid = (page: UiPage, id: string): UiLocator => page.locator(`[data-testid="${id}"]`);

test('container context menu labels and order', async ({ relaunch }) => {
  const page = await dockerPage(relaunch, [container(OLD_ID, 'solo', 'running')]);

  await tid(page, 'docker-row').click({ button: 'right' });
  const menu = tid(page, 'context-menu');
  await expect(menu).toBeVisible();
  await expect(menu.locator('[data-testid^="menu-item-"]')).toHaveText([
    'Start',
    'Stop',
    'Restart',
    'Logs',
    'Open terminal',
    'Copy ID',
    'Copy name',
  ]);
});

test('empty container list says what to do next', async ({ relaunch }) => {
  const page = await dockerPage(relaunch, []);

  const empty = tid(page, 'docker-panel').locator('[data-testid="docker-list-empty"]');
  await expect(empty).toContainText('No containers yet');
  await expect(empty).toContainText('Start one with docker run or docker compose up.');
});

// No "delete container" confirm exists; the destructive container confirm is the recreate confirm.
test('recreate confirm: title, body and buttons', async ({ relaunch }) => {
  const page = await dockerPage(relaunch, [container(OLD_ID, 'solo', 'running')]);

  await tid(page, 'docker-row').click();
  await tid(page, 'docker-tab-edit').click();
  await tid(page, 'docker-edit-tab-recreate').click();
  await tid(page, 'docker-edit-image').fill('alpine:3.21');
  await tid(page, 'docker-edit-apply-recreate').click();

  const dialog = tid(page, 'docker-edit-dialog');
  await expect(dialog).toBeVisible();
  await expect(dialog.getByRole('heading', { name: 'Recreate container?' })).toBeVisible();
  await expect(dialog).toContainText(
    'The engine can’t change these settings on an existing container. A new container replaces this one.',
  );
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveCount(0);
  await expect(tid(page, 'docker-edit-confirm')).toHaveText('Recreate now');
});

const SCRIPT = customScript();

const DIR = {
  path: '/kira/automations/script-1',
  mode: 'kira',
  base: '/kira',
  blocker: '',
  branch: '',
  pending: false,
};

const PREVIEW = {
  kind: 'script',
  missing: [],
  blocker: '',
  dir: DIR,
  body: SCRIPT.command,
  prompt: [],
  suffix: '',
  env: [],
  command: 'make build',
  model: '',
  maxBudgetUsd: 0,
  timeout: '',
  tools: [],
  allowedTools: [],
  mcpServers: [],
  hash: 'h1',
  needs: { tasks: [], branches: [] },
  ade: null,
};

const AUTOMATIONS: ControlSnapshot[] = [
  { channel: IPC.customScriptsList, response: { collections: [], scripts: [SCRIPT] } },
  { channel: IPC.scriptRunsResolveDir, response: DIR },
  { channel: IPC.scriptRunsPreview, response: PREVIEW },
  { channel: IPC.terminalOpen, response: { shell: '/bin/zsh' } },
];

async function openAutomations(page: UiPage): Promise<void> {
  await modeTab(page, 'automations').click();
  await expect(tid(page, 'automations-panel')).toBeVisible();
}

test('remove script confirm: title, body and buttons', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: AUTOMATIONS });
  await openAutomations(page);

  await tid(page, `script-${SCRIPT.id}`).click({ button: 'right' });
  await tid(page, 'menu-item-remove').click();

  const dialog = tid(page, 'confirm-dialog');
  await expect(dialog.getByRole('heading', { name: 'Remove script?' })).toBeVisible();
  await expect(tid(page, 'confirm-dialog-message')).toHaveText(
    '“Build all” will no longer appear in Runs.',
  );
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toHaveCount(0);
  await expect(tid(page, 'confirm-dialog-confirm')).toHaveText('Remove');
});

test('run script dialog primary action is Run', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: AUTOMATIONS });
  await openAutomations(page);

  await tid(page, `script-${SCRIPT.id}`).locator('[data-testid="script-play"]').click();
  await expect(tid(page, 'run-dialog')).toBeVisible();
  await expect(tid(page, 'run-start')).toHaveText(/^Run/);
  await expect(tid(page, 'run-dialog').getByRole('button', { name: 'Cancel' })).toHaveCount(0);
});

test('tab strip menu offers Close, Close others, Close to the right, Close all', async ({
  relaunch,
}) => {
  const { window: page } = await relaunch({ control: AUTOMATIONS });
  await openAutomations(page);

  await tid(page, 'tab-strip-new').click();
  const tab = page.locator('[data-testid="tab-strip-wrapper"] [data-testid="tab"]');
  await expect(tab).toHaveCount(1);

  await tab.first().click({ button: 'right' });
  await expect(tid(page, 'menu-item-close')).toContainText('Close');
  await expect(tid(page, 'menu-item-close-others')).toHaveText('Close others');
  await expect(tid(page, 'menu-item-close-to-the-right')).toHaveText('Close to the right');
  await expect(tid(page, 'menu-item-close-all')).toHaveText('Close all');
});
