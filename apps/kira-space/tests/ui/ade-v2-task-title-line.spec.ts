import { defaultSettings } from '../support/appConstants';
import { expect, style, test, type UiPage } from './fixtures';
import { adeBoardSnapshot, openPlan, selectTask, showSide } from './support/adeV2';
import { t } from './support/capture';
import { IPC } from './support/ipcChannels';
import { emitEvent } from './support/mockRuntime';

// Panel header title stays inside the task colour band at any title length, width or font size.
// Pure layout.

const LONG = 'Gypsy hypergraph typography query pyramid '.repeat(8).trim();

async function expectClear(page: UiPage): Promise<void> {
  const [band, title, actions] = await Promise.all([
    page.locator(`${t('ade-panel-head')} ${t('ade-task-band')}`).boundingBox(),
    page.locator(t('ade-panel-title')).boundingBox(),
    page.locator(t('ade-panel-actions')).boundingBox(),
  ]);
  if (!band || !title || !actions) throw new Error('panel header boxes missing');
  expect(title.x + title.width).toBeLessThanOrEqual(band.x + band.width + 1);
  expect(title.y).toBeGreaterThanOrEqual(band.y);
  expect(title.y + title.height).toBeLessThanOrEqual(band.y + band.height + 1);
  // Actions share the title's row when it fits, else wrap under it; never over it.
  expect(actions.x >= title.x + title.width - 1 || actions.y >= title.y + title.height - 1).toBe(
    true,
  );
  expect(actions.y + actions.height).toBeLessThanOrEqual(band.y + band.height + 1);
  await expect(page.locator(`${t('ade-panel-head')} ${t('ade-task-line')}`)).toHaveCount(0);
  const lineHeight = await style(page.locator(t('ade-panel-title')), 'line-height').then(
    Number.parseFloat,
  );
  // GPUI snaps the box to whole pixels, so a 26.67px line draws in 26.
  expect(title.height).toBeGreaterThanOrEqual(Math.floor(lineHeight));
}

// The appearance push both renderers apply the font size from.
const setFont = (page: UiPage, px: number) =>
  emitEvent(page, IPC.settingsChanged, {
    ...defaultSettings,
    appearance: { ...defaultSettings.appearance, fontSize: px },
  });

test('a long task title stays inside the colour band at every width and font size', async ({
  relaunch,
}) => {
  const { window: page } = await openPlan(relaunch, [
    adeBoardSnapshot((b) => {
      const task = b.tasks.find((x) => x.id === 'T_alerts');
      if (task) task.title = LONG;
    }),
  ]);
  for (const width of [1440, 900]) {
    await page.setViewportSize({ width, height: 900 });
    for (const font of [12, 20]) {
      await setFont(page, font);
      await selectTask(page, 'T_alerts');
      const title = page.locator(t('ade-panel-title'));
      await expect(title).toHaveValue(LONG);
      await expectClear(page);
      await title.focus();
      await expectClear(page);
      await title.blur();
    }
  }
});

test('a long branch name stays inside its Details row and the panel', async ({ relaunch }) => {
  const { window: page } = await openPlan(relaunch, [
    adeBoardSnapshot((b) => {
      const branch = b.branches.find((x) => x.id === 'b_cart');
      if (branch) branch.name = `feature/${LONG.replaceAll(' ', '-')}`;
    }),
  ]);
  await page.setViewportSize({ width: 900, height: 900 });
  await selectTask(page, 'T_cart');
  await showSide(page, 'main');
  const row = page.locator(`${t('ade-task-branch')}[data-branch-id="b_cart"]`);
  await expect(row.locator(t('ade-branch-name'))).toContainText('feature/Gypsy');
  const [rowBox, nameBox, panelBox] = await Promise.all([
    row.boundingBox(),
    row.locator(t('ade-branch-name')).boundingBox(),
    page.locator(t('ade-panel')).boundingBox(),
  ]);
  if (!rowBox || !nameBox || !panelBox) throw new Error('boxes missing');
  expect(nameBox.x + nameBox.width).toBeLessThanOrEqual(rowBox.x + rowBox.width + 1);
  expect(rowBox.x + rowBox.width).toBeLessThanOrEqual(panelBox.x + panelBox.width + 1);
  await expectClear(page);
});
