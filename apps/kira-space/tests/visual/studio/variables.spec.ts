import { expect, look, scroll, studioTest as test } from '../../ui/fixtures';
import { openHttpMode } from '../../ui/studio/support/apiMode';
import { openVariablesTab } from '../../ui/studio/support/apiRows';
import { IPC } from '../../ui/support/ipcChannels';
import { COL, env, row, variablesControl } from './variablesFixtures';

// The Variables tab at rest (grid, narrow single column) and the request's variables popover.

const CONTROL = variablesControl('blue');

test('Variables tab at rest', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await openHttpMode(page);
  await openVariablesTab(page);
  await expect(page.locator('[data-testid="matrix-row-token"]')).toBeVisible();
  await look(page.locator('[data-testid="variables-matrix"]'), 'variables-matrix.png');
});

test('Variables tab narrow shows one column', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await openHttpMode(page);
  await openVariablesTab(page);
  await page.setViewportSize({ width: 900, height: 600 });
  await expect(page.locator('[data-testid="matrix-env-picker"]')).toBeVisible();
  await look(page.locator('[data-testid="variables-matrix"]'), 'variables-matrix-narrow.png');
});

test('Variables tab with 20 environments', async ({ relaunch }) => {
  const envs = Array.from({ length: 20 }, (_, i) =>
    env(
      `env-${i}`,
      `Environment ${String(i + 1).padStart(2, '0')}`,
      i,
      i === 0,
      i % 2 ? 'blue' : 'green',
    ),
  );
  const { window: page } = await relaunch({
    control: [
      ...CONTROL.filter(
        (c) => c.channel !== IPC.variablesListEnvironments && c.channel !== IPC.variablesList,
      ),
      { channel: IPC.variablesListEnvironments, response: envs },
      {
        channel: IPC.variablesList,
        args: { scope: 'collection', ownerId: COL },
        response: [
          row('collection', COL, 'base_url', { value: 'api.example.com' }),
          row('collection', COL, 'page_size', { value: '20' }),
        ],
      },
      ...envs.map((e, i) => ({
        channel: IPC.variablesList,
        args: { scope: 'environment', ownerId: e.id },
        response: [
          row('environment', e.id, 'base_url', { value: `env${i + 1}.example.com` }),
          row('environment', e.id, 'token', { isSecret: true, secretSet: i % 3 !== 0 }),
        ],
      })),
    ],
  });
  await openHttpMode(page);
  await openVariablesTab(page);
  await expect(page.locator('[data-testid="matrix-row-token"]')).toBeVisible();
  // Scrolled to the middle, so the pinned Name column sits over scrolled environment columns.
  const matrix = scroll(page.locator('[data-testid="variables-matrix-scroll"]'));
  const { width, clientWidth } = await matrix.read();
  await matrix.to({ left: (width - clientWidth) / 2 });
  await look(page.locator('[data-testid="variables-matrix"]'), 'variables-matrix-20-envs.png');
});

test('request variables popover', async ({ relaunch }) => {
  const { window: page } = await relaunch({ control: CONTROL });
  await openHttpMode(page);
  await page
    .locator(`[data-testid="collection-row"][data-id="${COL}"]`)
    .locator('[data-testid="tree-twisty"]')
    .click();
  await page.locator('[data-testid="collection-row"][data-id="item-1"]').dblclick();
  await page.click('[data-testid="http-unresolved-chip"]');
  await expect(page.locator('[data-testid="request-var-missing_key"]')).toBeVisible();
  await look(page.locator('[data-testid="request-variables"]'), 'request-variables.png');
});
