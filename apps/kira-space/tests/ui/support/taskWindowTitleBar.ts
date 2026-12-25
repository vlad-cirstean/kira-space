import type { UiPage } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';
import { codicon, part } from '@workbench/testing/ui/driver/parts';
import { style } from '@workbench/testing/ui/driver/web';
import { BAND_RGB } from './adeV2';

// Shared assertions for the Files, Review and Proof window title bars (TaskWindowTitleBar).

export interface TaskWindowBarExpect {
  kind: string;
  icon: string;
  banded: boolean;
  meta: boolean;
  actions: boolean;
}

const slot = (name: string) => `[data-slot="${name}"]`;

export async function expectTaskWindowTitleBar(
  page: UiPage,
  want: TaskWindowBarExpect,
): Promise<void> {
  const bar = page.locator(part('title-drag'));
  await expect(bar).toHaveCount(1);
  expect((await bar.boundingBox())?.height).toBe(34);
  await expect(bar).toHaveCSS('padding-left', '84px');
  await expect(bar.locator(slot('task-window-title-bar'))).toHaveCount(1);

  const identity = bar.locator(slot('window-identity'));
  await expect(identity.locator(slot('window-kind'))).toHaveText(want.kind);
  await expect(identity.locator(codicon(want.icon))).toBeVisible();
  const title = identity.locator(part('window-title'));
  if ((await title.count()) > 0) await expect(title).toHaveCSS('font-weight', '500');

  const meta = bar.locator(slot('window-meta'));
  const actions = bar.locator(slot('window-actions'));
  await expect(meta).toHaveCount(want.meta ? 1 : 0);
  await expect(actions).toHaveCount(want.actions ? 1 : 0);

  const [barBox, idBox] = await Promise.all([bar.boundingBox(), identity.boundingBox()]);
  if (want.meta) {
    const metaBox = await meta.boundingBox();
    expect(idBox?.x).toBeLessThan(metaBox?.x ?? 0);
  }
  if (want.actions) {
    const actionsBox = await actions.boundingBox();
    expect(idBox?.x).toBeLessThan(actionsBox?.x ?? 0);
    if (want.meta) {
      const metaBox = await meta.boundingBox();
      expect(metaBox?.x).toBeLessThan(actionsBox?.x ?? 0);
    }
    // TitleBarBase pads the right edge 6px.
    const right = (actionsBox?.x ?? 0) + (actionsBox?.width ?? 0);
    expect(Math.abs((barBox?.x ?? 0) + (barBox?.width ?? 0) - 6 - right)).toBeLessThanOrEqual(1);
    for (const button of await actions.getByRole('button', { includeHidden: true }).all()) {
      expect((await button.boundingBox())?.height).toBe(22);
    }
  }

  const band = page.locator('[data-testid="ade-task-band"]');
  if (want.banded) {
    expect(BAND_RGB).toContain(await style(band, 'background-color'));
    await expect(bar).toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  } else {
    await expect(band).toHaveCount(0);
    await expect(bar).not.toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  }
}
