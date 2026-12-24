import type { UiLocator } from '@workbench/testing/ui/driver/api';
import { expect } from '@workbench/testing/ui/driver/expect';

export async function expectOn(item: UiLocator): Promise<void> {
  await expect(item).toHaveAttribute('aria-pressed', 'true');
}

// A click on the selected item changes nothing: a single-select group never empties.
export async function expectStaysOnAfterClick(item: UiLocator): Promise<void> {
  await expectOn(item);
  await item.click();
  await expectOn(item);
}
